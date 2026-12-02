//! The `sedonac` command (`sedonac.Main.main`).

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    sedonac::cli::main(&args);
}
