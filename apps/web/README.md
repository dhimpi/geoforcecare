# GeoForceCare — `apps/web`

Kulit HTTP (Laravel for Rust) di atas crate `crates/gfc-*`. Logika inti ada di crate;
aplikasi ini hanya menyajikan `/api/v1/gfc/*`.

## Konsol web (Inertia)

Selain API, aplikasi menyajikan halaman baca-saja untuk operator:

| Rute | Isi | Sumber data |
|---|---|---|
| `/live` | Status gunung api apa adanya + peta + kejadian CAP | `MagmaHub` (lewat `live_status`) |
| `/audit` | Rantai transparansi, signed tree head, revokasi, penghitung penolakan | `GET /api/v1/gfc/audit/log` |
| `/posko`, `/booking`, `/evaluasi`, `/simulasi` | Kerangka halaman; belum disambungkan ke endpoint | — |

Handler-nya (`src/http/handlers/pages.rs`) hanya memetakan data yang sudah ada ke
props halaman; tidak ada aturan domain yang dihitung ulang di lapisan ini. Rute
`/` tetap halaman sambutan bawaan.

Untuk melihat `/live` berisi data, isi `.env` lokal: `DATABASE_URL` (PostGIS),
`GFC_ROOT_SEED`/`GFC_REGION_SEED`/`GFC_RECEIPT_SEED` (hex 64 karakter, **bukan**
nilai uji repo), `GFC_ADMIN_TOKEN`, lalu `GFC_MAGMA_LIVE=true` beserta
`MAGMA_APP_ID`/`MAGMA_SECRET_KEY`. Tanpa hub MAGMA, halaman menampilkan keadaan
kosong beserta alasannya, bukan status contoh.


## Menyiapkan database test

Test integrasi memakai PostgreSQL/PostGIS nyata dan **tidak** menyentuh DB dev
`geoforcecare`. `src/testing.rs` memanggil `refresh_database()`, jadi setiap test
meminjam slot DB yang sudah dimigrasi (mis. `gfc_web_test_1`) dan me-rollback-nya
saat selesai. Akibatnya:

- Role DB harus punya **`CREATEDB`** agar bisa membuat slot DB per test.
- DB test `gfc_web_test` harus ada dan sudah punya ekstensi `postgis`.
- `.env.testing` **tidak** di-track; arahkan `DATABASE_URL` ke DB test lewat file
  lokal atau environment proses. CI menyetel `DATABASE_URL` dari workflow.

Cara termudah (memakai layanan `db` di `docker-compose.yml`):

```bash
docker compose up -d db
just test-db                                   # membuat gfc_web_test + PostGIS + CREATEDB
cd apps/web && DATABASE_URL='postgres://gfc:gfc@127.0.0.1:5432/gfc_web_test?sslmode=disable' \
    cargo run -q -- migrate --force && cargo test
```

Setara manual:

```bash
docker compose exec db createdb -U gfc gfc_web_test
docker compose exec db psql -U gfc -d gfc_web_test -c 'CREATE EXTENSION IF NOT EXISTS postgis'
docker compose exec db psql -U gfc -d postgres -c 'ALTER ROLE gfc CREATEDB'
```

`just test-web` menjalankan migrasi lalu seluruh test (butuh `DATABASE_URL` di atas).

## Fail-fast saat start

Di luar `APP_ENV=testing`, server **menolak boot** bila `GFC_ROOT_SEED`,
`GFC_REGION_SEED`, `GFC_RECEIPT_SEED`, `GFC_ADMIN_TOKEN`, atau `DATABASE_URL`
kosong. Selain itu nilai uji yang diketahui juga **ditolak** di luar testing:
seed repo `1111…`/`2222…`/`3333…`, token `test-admin-token` dan `ci-test-admin-token`.
Pesan error hanya menyebut nama variabel, tidak pernah nilainya, dan tidak ada
fallback ke seed test. Dijaga oleh `tests/startup.rs`.

`cargo run -- migrate` ikut mem-boot aplikasi, jadi migrasi juga menuntut trust
anchor yang sama (ketiga seed selalu wajib; token admin dan `DATABASE_URL` wajib
di luar testing). Di CI job test menyetel **`APP_ENV=testing`** sehingga guard
non-testing tidak berlaku sementara seed uji repo sah dipakai.

> Konsekuensi lokal: `.env` dev yang masih memakai seed `1111…`/`2222…`/`3333…`
> dengan `APP_ENV=local` kini gagal start. Ganti seed-nya, atau jalankan alat
> dev dengan `APP_ENV=testing`.

---

<p align="center"><a href="https://laravel.com" target="_blank"><img src="https://raw.githubusercontent.com/laravel/art/master/logo-lockup/5%20SVG/2%20CMYK/1%20Full%20Color/laravel-logolockup-cmyk-red.svg" width="400" alt="Laravel Logo"></a></p>

## About Laravel

Laravel for Rust is a full-stack web framework built for ambitious applications. We believe building software should be a productive, rewarding experience from day one. Laravel gives you everything you need out of the box by handling the foundational pieces of modern web development, such as:

- [Simple, fast routing engine](https://laravel.com/rust/docs/routing).
- Modern frontends in React or Vue with [Inertia](https://laravel.com/rust/docs/inertia).
- Expressive [request validation](https://laravel.com/rust/docs/validation).
- Multiple back-ends for [session](https://laravel.com/rust/docs/session) and [cache](https://laravel.com/rust/docs/cache) storage.
- Expressive, intuitive [database ORM](https://laravel.com/rust/docs/models).
- Database agnostic [schema migrations](https://laravel.com/rust/docs/migrations).
- [Robust background job processing](https://laravel.com/rust/docs/queues).
- [Concurrent task management](https://laravel.com/rust/docs/tasks).
- [Durable, fault-tolerant workflows](https://laravel.com/rust/docs/workflows).
- [Real-time event broadcasting](https://laravel.com/rust/docs/broadcasting).

Laravel is accessible, powerful, and provides tools required for large, robust applications.

## Learning Laravel

Laravel for Rust has extensive and thorough [documentation](https://laravel.com/rust/docs), making it a breeze to get started with the framework. If you're new to Laravel for Rust, start with the [installation guide](https://laravel.com/rust/docs/installation).

## Code of Conduct

In order to ensure that the Laravel community is welcoming to all, please review and abide by the [Code of Conduct](https://laravel.com/docs/contributions#code-of-conduct).

## Security Vulnerabilities

Please review [our security policy](https://github.com/laravel/rust/security/policy) on how to report security vulnerabilities.

## License

Laravel for Rust is open-sourced software licensed under the [MIT license](https://opensource.org/licenses/MIT).
