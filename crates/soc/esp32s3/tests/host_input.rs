//! Host messages are untrusted even when a browser normally sends small inputs.
use esp_soc::{board::BoardModel, picture::Picture, web::WebServer};
use std::sync::{Arc, Mutex};

#[derive(emu_snap::Snap)]
struct InputBoard(Arc<Mutex<Vec<Picture>>>);

impl BoardModel for InputBoard {
    fn name(&self) -> &'static str { "input-test" }
    fn encoder(&self) -> Option<(u8, u8)> { Some((1, 2)) }
    fn set_camera_picture(&mut self, picture: Picture) -> Result<(), &'static str> { self.0.lock().unwrap().push(picture); Ok(()) }
}

fn fixture() -> (esp32s3::Machine, WebServer, Arc<Mutex<Vec<Picture>>>) {
    let mut machine = esp32s3::machine_at_240([1, 2, 3, 4, 5, 6]);
    let pictures = Arc::new(Mutex::new(Vec::new()));
    machine.bus.board = Box::new(InputBoard(pictures.clone()));
    let web = WebServer::queued();
    machine.web = Some(web.clone());
    (machine, web, pictures)
}

#[test]
fn camera_plain_input_channel_needs_no_web_server() {
    let (mut machine, _, pictures) = fixture();
    machine.web = None;
    machine.camera_input = Some(Arc::new(Mutex::new(Some(Picture { w: 1, h: 1, rgb: vec![1, 2, 3] }))));
    machine.run(0);
    assert_eq!(pictures.lock().unwrap()[0].rgb, [1, 2, 3]);
    assert!(machine.camera_input.as_ref().unwrap().lock().unwrap().is_none());
    assert!(machine.web.is_none());
}
