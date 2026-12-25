mod fm;
mod html;
mod hud;
mod pty;
mod rss;
mod server;
mod store;
mod svg;
mod sysinfo;

use std::env;
use std::path::PathBuf;
use std::process;

fn print_help() {
    println!(
        "openstick-hub v{} (Ultra-Lightweight Rust Server for OpenStick)\n\
         \n\
         Penggunaan:\n\
         \topenstick-hub serve [--bind 0.0.0.0:80] [--data-dir /var/lib/openstick-hub]\n\
         \topenstick-hub hud\n\
         \topenstick-hub collect [--data-dir /var/lib/openstick-hub]\n\
         \topenstick-hub rss-fetch [--data-dir /var/lib/openstick-hub]\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let prog = args
        .first()
        .and_then(|s| std::path::Path::new(s).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("openstick-hub");

    // Support symlink invocation: `hud` or `openstick-hud`
    if prog == "hud" || prog == "openstick-hud" {
        hud::print_hud();
        return;
    }

    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("serve");
    let mut bind = String::from("0.0.0.0:80");
    let mut data_dir = PathBuf::from("/var/lib/openstick-hub");

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" if i + 1 < args.len() => {
                bind = args[i + 1].clone();
                i += 2;
            }
            "--data-dir" if i + 1 < args.len() => {
                data_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }

    match sub {
        "serve" => {
            let st = store::Store::open(data_dir);
            if let Err(e) = server::run_server(&bind, st) {
                eprintln!("Error: {e}");
                process::exit(1);
            }
        }
        "hud" => {
            hud::print_hud();
        }
        "collect" => {
            let st = store::Store::open(data_dir);
            let sample = sysinfo::collect_metric_sample();
            st.push_metric(sample);
            println!("OK");
        }
        "rss-fetch" => {
            let st = store::Store::open(data_dir);
            println!("{}", rss::fetch_all_feeds(&st));
        }
        "--help" | "-h" | "help" => print_help(),
        other => {
            eprintln!("Subcommand tidak dikenal: {other}");
            print_help();
            process::exit(1);
        }
    }
}
