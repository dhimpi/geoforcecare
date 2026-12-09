"""Estimasi posisi pendaki (CLAUDE.md §9).

Metode: particle filter pada graf jalur + DEM, model kecepatan lereng Tobler (kode sendiri).
Masukan: observasi beacon terverifikasi (seg_no, offset, posisi GPS relay); keluaran: posterior
posisi + radius p90 (`PositionResponse`).

Status: kerangka (9 Des); implementasi Hari 2.

Migrasi dari backend-rust/src/datascience/particle_filter.rs (file lama kosong).
"""
