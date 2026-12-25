//! Property tests over what a firmware can send to the chip models: any I2C transaction to
//! every I2C chip, any command and data stream to every display controller, any SPI transfer to
//! the SPI parts, any line to the cellular modems' AT interpreters. The property is the
//! robustness rule of the project: no input from the guest panics or hangs a model.
//! `PROPTEST_CASES=100000 cargo test --release -p chips --test fuzz` runs a long campaign.
use esp_periph::i2c::I2cDevice;
use proptest::prelude::*;

/// Every I2C chip model, by index (`I2C_CHIPS` of them).
const I2C_CHIPS: usize = 78;
fn i2c_chip(i: usize) -> Box<dyn I2cDevice> {
    match i {
        0 => Box::new(chips::audio::aw87559::Aw87559::default()),
        1 => Box::new(chips::audio::aw88298::Aw88298::default()),
        2 => Box::new(chips::audio::es7210::Es7210::default()),
        3 => Box::new(chips::audio::es7243e::Es7243e::default()),
        4 => Box::new(chips::audio::es8156::Es8156::default()),
        5 => Box::new(chips::audio::es8311::Es8311::default()),
        6 => Box::new(chips::audio::es8374::Es8374::default()),
        7 => Box::new(chips::audio::es8388::Es8388::new(chips::audio::es8388::Output::Out1)),
        8 => Box::new(chips::audio::es8389::Es8389::default()),
        9 => Box::new(chips::audio::pcm5122::Pcm5122::default()),
        10 => Box::new(chips::audio::tas2780::Tas2780::new(0)),
        11 => Box::new(chips::audio::tas5805m::Tas5805m::default()),
        12 => Box::new(chips::audio::tlv320aic3104::Tlv320aic3104::new(chips::audio::tlv320aic3104::Output::Headphone)),
        13 => Box::new(chips::camera::gc0308::Gc0308::default()),
        14 => Box::new(chips::camera::gc2145::Gc2145::default()),
        15 => Box::new(chips::camera::ov02c10::Ov02c10::default()),
        16 => Box::new(chips::camera::ov2640::Ov2640::default()),
        17 => Box::new(chips::camera::ov5640::Ov5640::new(chips::camera::ov5640::Variant::Ov5640)),
        18 => Box::new(chips::camera::sc101iot::Sc101iot::default()),
        19 => Box::new(chips::camera::sc2336::Sc2336::default()),
        20 => Box::new(chips::clock::si5351::Si5351::default()),
        21 => Box::new(chips::touch::axs15231b::Axs15231bTouch::default()),
        22 => Box::new(chips::touch::hi8561::Hi8561Touch::new(540, 1168)),
        23 => Box::new(chips::touch::spd2010::Spd2010Touch::default()),
        24 => Box::new(chips::display::ssd1306::Oled::new(chips::display::ssd1306::SSD1306)),
        25 => Box::new(chips::touch::st7123::St7123::new(chips::touch::st7123::Variant::St7123, 720, 1280)),
        26 => Box::new(chips::touch::st77922::St77922Touch::default()),
        27 => Box::new(chips::display::waveshare_dsi_mcu::WaveshareDsiMcu::default()),
        28 => Box::new(chips::dsp::xu316::Xu316::new([1, 2, 3])),
        29 => Box::new(chips::dsp::xvf3800::Xvf3800::default()),
        30 => Box::new(chips::io_expander::aw9523b::Aw9523b::default()),
        31 => Box::new(chips::io_expander::ch32v003::Ch32v003::default()),
        32 => Box::new(chips::io_expander::m5ioe1::M5ioe1::default()),
        33 => Box::new(chips::io_expander::pi4ioe5v6408::Pi4ioe5v6408::default()),
        34 => Box::new(chips::io_expander::stm32g030::EchoPyramidCtrl::default()),
        35 => Box::new(chips::io_expander::stm8::Stm8::default()),
        36 => Box::new(chips::io_expander::t_keyboard::TKeyboard::default()),
        37 => Box::new(chips::io_expander::tca8418::Tca8418::default()),
        38 => Box::new(chips::io_expander::tca9554::Pca953x::new(chips::io_expander::tca9554::Variant::Xl9555)),
        39 => Box::new(chips::led::lp5562::Lp5562::default()),
        40 => Box::new(chips::motion::bmi270::Bmi270::default()),
        41 => Box::new(chips::motion::bmm150::Bmm150::default()),
        42 => Box::new(chips::motion::icm_42607_p::Icm42607::default()),
        43 => Box::new(chips::motion::lis2dh12::Lis2dh12::new(chips::motion::lis2dh12::Variant::Lis3dh)),
        44 => Box::new(chips::motion::lsm6ds3tr_c::Lsm6ds3trC::default()),
        45 => Box::new(chips::motion::mpu6886::Mpu6886::default()),
        46 => Box::new(chips::motion::qma6100p::Qma6100p::default()),
        47 => Box::new(chips::motion::qmi8658::Qmi8658::default()),
        48 => Box::new(chips::power::axp192::Axp192::default()),
        49 => Box::new(chips::power::axp2101::Axp2101::default()),
        50 => Box::new(chips::power::bq27220::Bq27220::default()),
        51 => Box::new(chips::power::cw2017::Cw2017::default()),
        52 => Box::new(chips::power::ina226::Ina226::default()),
        53 => Box::new(chips::power::ina3221::Ina3221::default()),
        54 => Box::new(chips::power::ip5306::Ip5306::default()),
        55 => Box::new(chips::power::m5pm1::M5pm1::default()),
        56 => Box::new(chips::power::sy6970::Sy6970::default()),
        57 => Box::new(chips::rtc::bm8563::Bm8563::default()),
        58 => Box::new(chips::rtc::pcf85063a::Pcf85063a::default()),
        59 => Box::new(chips::rtc::rx8130ce::Rx8130ce::default()),
        60 => Box::new(chips::sensor::aht20::Aht20::default()),
        61 => Box::new(chips::sensor::bme280::Bme280::default()),
        62 => Box::new(chips::sensor::ltr553::Ltr553::new(chips::sensor::ltr553::Variant::Ltr553)),
        63 => Box::new(chips::sensor::sht30::Sht3x::default()),
        64 => Box::new(chips::sensor::sht40::Sht4x::default()),
        65 => Box::new(chips::sensor::shtc3::Shtc3::default()),
        66 => Box::new(chips::touch::chsc5816::Chsc5816::default()),
        67 => Box::new(chips::touch::cst3530::Cst3530::new(320, 480)),
        68 => Box::new(chips::touch::cst816::Cst816::new(chips::touch::cst816::Variant::Cst816s)),
        69 => Box::new(chips::touch::cst9220::Hynitron::new(chips::touch::cst9220::Variant::Cst328, 320, 480)),
        70 => Box::new(chips::touch::ft6336u::Ft6336u::default()),
        71 => Box::new(chips::touch::gt911::Gt911::new(chips::touch::gt911::Variant::Gt911, 480, 800)),
        72 => Box::new(chips::touch::gt9895::Gt9895::default()),
        73 => Box::new(chips::touch::mpr121::Mpr121::default()),
        74 => Box::new(chips::touch::tt21100::Tt21100::default()),
        75 => Box::new(chips::audio::tlv320aic3204::Tlv320aic3204::new(chips::audio::tlv320aic3204::Output::Headphone)),
        76 => Box::new(chips::touch::si12t::Si12t::default()),
        77 => Box::new(chips::analog::mcp4725::Mcp4725::default()),
        _ => unreachable!(),
    }
}

#[derive(Clone, Debug)]
enum I2cOp { Start(bool), Write(u8), Read, Stop }

fn i2c_ops() -> impl Strategy<Value = Vec<I2cOp>> {
    prop::collection::vec(prop_oneof![
        1 => any::<bool>().prop_map(I2cOp::Start),
        6 => any::<u8>().prop_map(I2cOp::Write),
        3 => Just(I2cOp::Read),
        1 => Just(I2cOp::Stop),
    ], 0..120)
}

proptest! {
    #[test]
    fn i2c_chips_take_any_transaction(chip in 0..I2C_CHIPS, ops in i2c_ops()) {
        let mut c = i2c_chip(chip);
        for op in ops {
            match op {
                I2cOp::Start(read) => { c.start(read); }
                I2cOp::Write(b) => { c.write(b); }
                I2cOp::Read => { c.read(); }
                I2cOp::Stop => c.stop(),
            }
        }
    }
}

// ------------------------------------------------------------------ displays

#[derive(Clone, Debug)]
enum PanelOp { Dc(bool), Bits(Vec<u8>, usize), Read(usize), Deselect, Clock(bool), Advance(u64), Rgb(u32, u32, Vec<u8>) }

fn panel_ops() -> impl Strategy<Value = Vec<PanelOp>> {
    prop::collection::vec(prop_oneof![
        3 => any::<bool>().prop_map(PanelOp::Dc),
        8 => (prop::collection::vec(any::<u8>(), 0..24), 0usize..200).prop_map(|(d, b)| PanelOp::Bits(d, b)),
        1 => (0usize..100).prop_map(PanelOp::Read),
        1 => Just(PanelOp::Deselect),
        2 => any::<bool>().prop_map(PanelOp::Clock),
        1 => (0u64..2_000_000_000).prop_map(PanelOp::Advance),
        1 => (0u32..64, 0u32..64, prop::collection::vec(any::<u8>(), 0..64)).prop_map(|(w, h, d)| PanelOp::Rgb(w, h, d)),
    ], 0..80)
}

proptest! {
    /// Any command and data stream to any display controller, on every serial path it has.
    #[test]
    fn displays_take_any_command_stream(spec in 0..chips::display::specs().len(), ops in panel_ops()) {
        let mut d = chips::display::build(chips::display::specs()[spec]);
        let mut now = 0u64;
        for op in ops {
            match op {
                PanelOp::Dc(l) => d.set_dc(l),
                // `bits` may claim more than the bytes hold, as a master's length register can
                PanelOp::Bits(data, bits) => d.write_bits(&data, bits.min(data.len() * 8)),
                PanelOp::Read(bits) => { d.read_bits(bits); }
                PanelOp::Deselect => d.deselect(),
                PanelOp::Clock(m) => { d.clock(m); }
                PanelOp::Advance(dt) => { now += dt; d.advance(now); }
                PanelOp::Rgb(w, h, data) => d.rgb_frame(w, h, &data),
            }
        }
        let _ = (d.frame(), d.status(), d.busy());
    }
}

// ------------------------------------------------------------------ SPI parts

fn spi_part(i: usize) -> Box<dyn chips::SpiDevice> {
    match i {
        0 => Box::new(chips::dsp::hx6538::Hx6538::new()),
        1 => Box::new(chips::radio::sx1262::Sx1262::new()),
        2 => Box::new(chips::touch::xpt2046::Xpt2046::new(320, 240)),
        _ => Box::new(chips::dsp::xu316::Xu316::new([1, 2, 3])),
    }
}

proptest! {
    #[test]
    fn spi_parts_take_any_transfer(part in 0usize..4, ops in prop::collection::vec((prop::collection::vec(any::<u8>(), 0..64), 0usize..300, any::<bool>(), any::<bool>(), 0u64..10_000_000), 0..40)) {
        let mut p = spi_part(part);
        let mut now = 0;
        for (tx, rx_len, full, deselect, dt) in ops {
            let rx_len = if full { tx.len() } else { rx_len };
            let _ = p.transfer(&tx, rx_len, full);
            if deselect { p.deselect(); }
            now += dt;
            p.advance(now);
            let _ = p.busy();
        }
    }
}

// ------------------------------------------------------------------ cellular modems (AT commands)

/// An AT command line: a command the modem knows with random arguments, or random bytes.
fn at_line() -> impl Strategy<Value = Vec<u8>> {
    let cmds = vec!["AT", "AT+CEREG=", "AT+CGMR", "AT+CGSN", "AT+CPIN?", "AT+CSQ", "AT+IPR=", "AT+MHTTPCFG=", "AT+MHTTPCONTENT=", "AT+MHTTPCREATE=",
                    "AT+MHTTPDEL=", "AT+MHTTPREQUEST=", "AT+MHTTPHEADER=", "AT+MIPCALL=", "AT+MIPCFG=", "AT+MIPCLOSE=", "AT+MIPOPEN=", "AT+MIPSEND=",
                    "AT+MIPSTATE=", "AT+MIPRD=", "AT+CFUN=", "AT+CGDCONT=", "AT+COPS?", "AT+ECNETCFG=", "AT+ECPCFG=", "AT+ECRST", "AT+XJCFG="];
    let arg = prop_oneof![
        (0u32..100_000).prop_map(|n| n.to_string()),
        Just("\"http://10.0.2.103\"".to_string()),
        Just("\"TCP\",\"10.0.2.102\",7".to_string()),
        Just("\"encoding\",0,1,1".to_string()),
        "[0-9a-fA-F\",]{0,40}",
        Just("-1".to_string()),
        Just("99999999999999999999".to_string()),
    ];
    prop_oneof![
        3 => (prop::sample::select(cmds), prop::collection::vec(arg, 0..6)).prop_map(|(c, args)| { let mut l = c.to_string(); l.push_str(&args.join(",")); l.push('\r'); l.into_bytes() }),
        1 => prop::collection::vec(any::<u8>(), 0..80),
    ]
}

fn modem(i: usize) -> Box<dyn chips::radio::UartPart> {
    if i == 0 { Box::new(chips::radio::ml307::Ml307::new()) } else { Box::new(chips::radio::nt26::Nt26::new()) }
}

proptest! {
    #[test]
    fn modems_take_any_at_command(m in 0usize..2, lines in prop::collection::vec((at_line(), 0u64..300_000, any::<bool>()), 1..30)) {
        let mut p = modem(m);
        p.set_powered(true, 0);
        let mut now = 1_000u64;
        for (line, dt, slow) in lines {
            for b in line { now += 10; p.receive(b, Some(if slow { 115_200 } else { 921_600 }), now); }
            let end = now + dt;
            while now < end { now += 5_000; let _ = p.transmit(now); }
        }
    }
}
