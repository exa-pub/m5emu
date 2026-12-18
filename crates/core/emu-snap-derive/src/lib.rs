//! `#[derive(Snap)]`: an `emu_snap::Snap` implementation that visits every field of a structure
//! or of an enum's current variant, in declaration order, so that one function both saves and
//! loads it. A field the snapshot must not hold (a cache rebuilt after a load, a host handle,
//! configuration that is not state) is marked `#[snap(skip)]`; a field whose type has no `Snap`
//! of its own names a function `fn(&mut T, &mut Snapper)` with `#[snap(with = path)]`.
//!
//! On the type: `#[snap(default)]` makes `Snap::fresh` (how a container grows on load) the type's
//! `Default`, which a structure with skipped fields needs to be created on load at all;
//! `#[snap(after_load = path)]` calls `path(&mut self)` once the fields are loaded (to empty the
//! caches the snapshot does not hold).
//!
//! Each visit starts with a tag, a hash of the type's name and of its fields' names, so that a
//! snapshot that does not fit the machine fails at the first structure that differs.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Data, DeriveInput, Fields, Type};

#[proc_macro_derive(Snap, attributes(snap))]
pub fn derive_snap(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(input) { Ok(t) => t.into(), Err(e) => e.to_compile_error().into() }
}

/// How a field is visited.
enum How { Visit, Skip, With(syn::Path) }

fn field_how(attrs: &[syn::Attribute]) -> syn::Result<How> {
    let mut how = How::Visit;
    for a in attrs.iter().filter(|a| a.path().is_ident("snap")) {
        a.parse_nested_meta(|meta| {
            if meta.path.is_ident("skip") { how = How::Skip; Ok(()) }
            else if meta.path.is_ident("with") { let s: syn::LitStr = meta.value()?.parse()?; how = How::With(s.parse()?); Ok(()) }
            else { Err(meta.error("expected `skip` or `with = \"path\"`")) }
        })?;
    }
    Ok(how)
}

fn type_attrs(attrs: &[syn::Attribute]) -> syn::Result<(bool, Option<syn::Path>)> {
    let (mut default, mut after) = (false, None);
    for a in attrs.iter().filter(|a| a.path().is_ident("snap")) {
        a.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") { default = true; Ok(()) }
            else if meta.path.is_ident("after_load") { let s: syn::LitStr = meta.value()?.parse()?; after = Some(s.parse()?); Ok(()) }
            else { Err(meta.error("expected `default` or `after_load = \"path\"`")) }
        })?;
    }
    Ok((default, after))
}

/// FNV-1a, for the tags.
fn fnv(text: &str) -> u32 { text.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) }

/// Whether a type mentions one of the generic parameters (and so needs a bound).
fn mentions(ty: &Type, params: &[String]) -> bool {
    let text = quote!(#ty).to_string();
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| params.iter().any(|p| p == w))
}

fn expand(input: DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let (default, after_load) = type_attrs(&input.attrs)?;
    let params: Vec<String> = input.generics.type_params().map(|p| p.ident.to_string()).collect();
    let mut generics = input.generics.clone();
    let mut bounds: Vec<Type> = Vec::new();
    let mut shape = name.to_string();

    let (body, fresh) = match &input.data {
        Data::Struct(s) => {
            let mut visits = Vec::new();
            let mut fresh_fields = Vec::new();
            let mut fresh_ok = true;
            for (i, f) in s.fields.iter().enumerate() {
                let member: Tokens = match &f.ident { Some(id) => quote!(#id), None => { let i = syn::Index::from(i); quote!(#i) } };
                shape += &format!(",{}", f.ident.as_ref().map_or(i.to_string(), |i| i.to_string()));
                let ty = &f.ty;
                // a field that exists only on some targets is visited only there
                let cfg: Vec<&syn::Attribute> = f.attrs.iter().filter(|a| a.path().is_ident("cfg")).collect();
                match field_how(&f.attrs)? {
                    How::Visit => {
                        if mentions(ty, &params) { bounds.push(ty.clone()); }
                        visits.push(quote!(#(#cfg)* ::emu_snap::Snap::snap(&mut self.#member, s);));
                        fresh_fields.push(quote!(#(#cfg)* #member: <#ty as ::emu_snap::Snap>::fresh()?));
                    }
                    How::With(path) => { visits.push(quote!(#(#cfg)* #path(&mut self.#member, s);)); fresh_ok = false; }
                    How::Skip => { shape += "~"; fresh_ok = false; }
                }
            }
            let fresh = if default { quote!(::core::option::Option::Some(::core::default::Default::default())) }
                else if !fresh_ok { quote!(::core::option::Option::None) }
                else { match &s.fields {
                    Fields::Unit => quote!(::core::option::Option::Some(#name)),
                    _ => quote!((|| ::core::option::Option::Some(#name { #(#fresh_fields),* }))()),
                } };
            (quote!(#(#visits)*), fresh)
        }
        Data::Enum(e) => {
            let mut current = Vec::new();
            let mut create = Vec::new();
            let mut visit = Vec::new();
            let mut fresh_tries = Vec::new();
            for (vi, v) in e.variants.iter().enumerate() {
                let vi = vi as u32;
                let vname = &v.ident;
                shape += &format!("|{vname}");
                let mut binds = Vec::new();
                let mut makes = Vec::new();
                let mut visits = Vec::new();
                for (i, f) in v.fields.iter().enumerate() {
                    let bind = format_ident!("f{}", i);
                    let ty = &f.ty;
                    let member: Tokens = match &f.ident { Some(id) => quote!(#id), None => { let i = syn::Index::from(i); quote!(#i) } };
                    shape += &format!(",{}", f.ident.as_ref().map_or(i.to_string(), |i| i.to_string()));
                    binds.push(quote!(#member: #bind));
                    match field_how(&f.attrs)? {
                        How::Visit => {
                            if mentions(ty, &params) { bounds.push(ty.clone()); }
                            visits.push(quote!(::emu_snap::Snap::snap(#bind, s);));
                            makes.push(quote!(#member: <#ty as ::emu_snap::Snap>::fresh()?));
                        }
                        How::With(path) => {
                            visits.push(quote!(#path(#bind, s);));
                            makes.push(quote!(#member: ::core::default::Default::default()));
                        }
                        How::Skip => { shape += "~"; makes.push(quote!(#member: ::core::default::Default::default())); }
                    }
                }
                current.push(quote!(Self::#vname { .. } => #vi,));
                let make = quote!((|| ::core::option::Option::Some(Self::#vname { #(#makes),* }))());
                create.push(quote!(#vi => #make,));
                fresh_tries.push(make);
                visit.push(quote!(#[allow(unused_variables)] Self::#vname { #(#binds),* } => { #(#visits)* }));
            }
            let fresh = if default { quote!(::core::option::Option::Some(::core::default::Default::default())) }
                else if fresh_tries.is_empty() { quote!(::core::option::Option::None) }
                else { let first = &fresh_tries[0]; let rest = &fresh_tries[1..]; quote!(#first #(.or_else(|| #rest))*) };
            let body = quote! {
                let current: u32 = match self { #(#current)* };
                let wanted = s.variant(current);
                if wanted != current {
                    let made: ::core::option::Option<Self> = match wanted { #(#create)* _ => ::core::option::Option::None };
                    match made {
                        ::core::option::Option::Some(v) => *self = v,
                        ::core::option::Option::None => { s.fail(::std::format!("cannot make variant {} of {} on load", wanted, ::core::any::type_name::<Self>())); return; }
                    }
                }
                match self { #(#visit)* }
            };
            (body, fresh)
        }
        Data::Union(u) => return Err(syn::Error::new_spanned(u.union_token, "Snap cannot be derived for a union")),
    };

    if !bounds.is_empty() {
        let wc = generics.make_where_clause();
        for b in &bounds { wc.predicates.push(syn::parse_quote!(#b: ::emu_snap::Snap)); }
    }
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let tag = fnv(&shape);
    let after = after_load.map(|p| quote!(if s.loading() && !s.failed() { #p(self); }));
    Ok(quote! {
        impl #impl_generics ::emu_snap::Snap for #name #ty_generics #where_clause {
            #[allow(unused_variables, clippy::all)]
            fn snap(&mut self, s: &mut ::emu_snap::Snapper) {
                s.tag(#tag, ::core::any::type_name::<Self>());
                #body
                #after
            }
            #[allow(unreachable_code, clippy::all)]
            fn fresh() -> ::core::option::Option<Self> where Self: Sized { #fresh }
        }
    })
}
