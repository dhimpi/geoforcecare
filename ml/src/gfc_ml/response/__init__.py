"""Analitik respons terhadap peringatan (CLAUDE.md §9, §10.3).

Metode: deteksi changepoint pergerakan (`ruptures`, BSD-2) untuk menentukan siapa bergerak
menjauh setelah peringatan, lalu Kaplan-Meier/Cox (`lifelines`, MIT) untuk kurva waktu respons
(`DetectResponses`). Headcount seketika TIDAK di sini -- itu di crates/gfc-exposure.

Status: kerangka (9 Des); survival analysis dijadwalkan Hari 3.

Migrasi dari backend-rust/src/datascience/survival_analysis.rs dan bagian analitik
backend-rust/src/ews/response_readiness.rs (file lama kosong).
"""
