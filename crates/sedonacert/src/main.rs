//! The `sedonacert` command (`sedonacert.Main.main`).

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    sedonacert::cli::main(&args);
}
