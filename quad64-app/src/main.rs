fn main() -> eframe::Result {
    quad64_app::run(std::env::args_os().nth(1).map(Into::into))
}
