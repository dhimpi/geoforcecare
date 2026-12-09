"""Deteksi anomali pada observasi beacon (CLAUDE.md §9, §13).

Metode: aturan kewajaran (kecepatan mustahil, jarak relay ke posisi klaim melebihi jangkauan BLE)
ditambah Isolation Forest (scikit-learn, BSD-3) sebagai lapisan kedua setelah verifikasi
kriptografis di crates/gfc-ledger.

Status: kerangka (9 Des).
"""
