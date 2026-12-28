fn main() -> eframe::Result {
    eframe::run_native("Memo", eframe::NativeOptions::default(), Box::new(|_| Ok(Box::new(memo::App::default()))))
}
