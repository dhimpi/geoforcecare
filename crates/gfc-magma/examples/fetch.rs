//! Fetches documented MAGMA endpoints through the adapter and saves the raw bodies
//! (exploration tool). Never prints the token or the credentials.
//!
//! ```text
//! cargo run -q -p gfc-magma --example fetch -- <out_dir> <interval_secs> <path_list_file>
//! ```
//!
//! The path list holds one documented path (optionally with a query) per line;
//! `#` starts a comment. `.env` is read from the current directory (repo root).
//! Every path is checked against the documented list before anything is sent.
//! Public endpoints go first, so a network/TLS problem shows up before the
//! single login is spent. Stops at the first 401, 403 or 429 without retrying.

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use gfc_magma::endpoints::{self, Auth};
use gfc_magma::{MagmaClient, MagmaConfig, MagmaError, TokenSource};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GAGAL: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out_dir, interval, list_file] = args.as_slice() else {
        return Err("pemakaian: fetch <folder_keluaran> <jeda_detik> <berkas_daftar_path>".into());
    };
    // dotenvy's error can quote the offending line, so never print it.
    dotenvy::from_path(".env")
        .map_err(|_| "gagal membaca .env (isi tidak ditampilkan)".to_owned())?;
    let interval: u64 = interval
        .parse()
        .map_err(|_| "jeda_detik harus bilangan bulat".to_owned())?;
    let cfg = MagmaConfig::from_env()
        .map_err(|e| e.to_string())?
        .with_min_request_interval(Duration::from_secs(interval));
    let mut client = MagmaClient::new(cfg).map_err(|e| e.to_string())?;

    let list =
        std::fs::read_to_string(list_file).map_err(|e| format!("gagal membaca daftar: {e}"))?;
    let mut public = Vec::new();
    let mut bearer = Vec::new();
    for line in list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let path = line.split_once('?').map_or(line, |(p, _)| p);
        match endpoints::match_documented(path) {
            Some(e) if e.auth == Auth::Public => public.push(line),
            Some(_) => bearer.push(line),
            None => {
                return Err(format!(
                    "tidak terdokumentasi, dibatalkan sebelum ada request: {path}"
                ));
            }
        }
    }

    let out = Path::new(out_dir);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut index =
        String::from("no\tstatus\tbytes\tcontent_type\tfetched_at_unix\tendpoint\tpath\tfile\n");
    let mut n = 0usize;

    for path in public {
        n += 1;
        fetch_one(&mut client, n, path, out, &mut index).await?;
    }
    if !bearer.is_empty() {
        match client.ensure_token().await.map_err(|e| e.to_string())? {
            TokenSource::Reused => println!("token: dipakai ulang dari state (tanpa login)"),
            TokenSource::LoggedIn => println!("token: login sukses (1 login terpakai)"),
        }
        let info = client.token_info();
        println!(
            "token: type={:?} expired_at={:?} days_remaining={:?}",
            info.token_type, info.expired_at, info.days_remaining
        );
        for path in bearer {
            n += 1;
            fetch_one(&mut client, n, path, out, &mut index).await?;
        }
    }

    std::fs::write(out.join("index.tsv"), index).map_err(|e| e.to_string())?;
    println!("selesai: {n} permintaan, hasil di {}", out.display());
    Ok(())
}

async fn fetch_one(
    client: &mut MagmaClient,
    n: usize,
    path: &str,
    out: &Path,
    index: &mut String,
) -> Result<(), String> {
    match client.get(path).await {
        Ok(f) => {
            let content_type = f.content_type.as_deref().unwrap_or("");
            let ext = if content_type.contains("json") {
                "json"
            } else if content_type.contains("xml") {
                "xml"
            } else if content_type.starts_with("image/") {
                "img"
            } else {
                "txt"
            };
            let file = format!("{n:02}_{}.{ext}", slug(path));
            std::fs::write(out.join(&file), &f.body).map_err(|e| e.to_string())?;
            println!("[{n:02}] {} {:>8} B  {path}", f.status, f.body.len());
            let _ = writeln!(
                index,
                "{n}\t{}\t{}\t{content_type}\t{}\t{}\t{path}\t{file}",
                f.status,
                f.body.len(),
                f.fetched_at_unix,
                f.endpoint.template
            );
            Ok(())
        }
        Err(MagmaError::Http {
            status,
            retry_after_secs,
            message,
        }) => {
            println!("[{n:02}] HTTP {status}  {path}  ({message})");
            let _ = writeln!(index, "{n}\t{status}\t0\t\t\t\t{path}\t");
            if matches!(status, 401 | 403 | 429) {
                return Err(format!(
                    "berhenti pada HTTP {status} (Retry-After: {retry_after_secs:?}); tidak mencoba ulang"
                ));
            }
            Ok(())
        }
        Err(e) => Err(format!("[{n:02}] {path}: {e}")),
    }
}

fn slug(path: &str) -> String {
    path.trim_start_matches("/api/")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(80)
        .collect()
}
