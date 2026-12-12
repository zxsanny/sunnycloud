//! AZ-4005 (spike S7): times Argon2id v0x13, p = 1, 32-byte output, one parameter set per process.
//! usage: argon-probe M_MIB T RUNS    prints one line: m t runs p50_ms p95_ms max_ms peak_rss_kib
use std::time::Instant;

use argon2::{Algorithm, Argon2, Params, Version};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<u32> = std::env::args().skip(1).map(|a| a.parse()).collect::<Result<_, _>>()?;
    let [m_mib, t, runs] = args[..] else {
        return Err("usage: argon-probe M_MIB T RUNS".into());
    };
    let params = Params::new(m_mib * 1024, t, 1, Some(32)).map_err(|e| e.to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut ms = Vec::new();
    let mut check = 0u8;
    for run in 0..runs {
        let mut key = [0u8; 32];
        let start = Instant::now();
        // The block memory is allocated inside the call, as in one unlock.
        argon
            .hash_password_into(b"correct horse battery staple!", &[run as u8; 16], &mut key)
            .map_err(|e| e.to_string())?;
        ms.push(start.elapsed().as_secs_f64() * 1000.0);
        check ^= key[0];
    }
    ms.sort_by(f64::total_cmp);
    let rank = |p: f64| ms[((p * ms.len() as f64).ceil() as usize).max(1) - 1];
    let status = std::fs::read_to_string("/proc/self/status")?;
    let peak = status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.split_whitespace().next())
        .ok_or("no VmHWM")?;
    println!(
        "m={m_mib} t={t} runs={runs} p50={:.0} p95={:.0} max={:.0} peak_kib={peak} check={check}",
        rank(0.5),
        rank(0.95),
        ms[ms.len() - 1]
    );
    Ok(())
}
