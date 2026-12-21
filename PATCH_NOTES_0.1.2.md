# MOBS 0.1.2 — Rust derleme hata düzeltmeleri

- `src-tauri/src/install.rs`: async kurulum bloğunun hata türü `String` olarak korunur; üç `ok_or` dönüşü `ok_or_else(|| ... .to_string())` biçimine dönüştürüldü. Bu, `?` üzerinde E0277 / E0308 ve devamındaki `str` boyut hatalarını hedefler.
- `src-tauri/src/runtime.rs`, `mods.rs`, `properties.rs`: `storage::get` / `storage::all` fonksiyonlarının istediği `&rusqlite::Connection` türüne ulaşmak için `MutexGuard` açıkça dereference edildi (`&*state.db.lock()...`). Bu, E0308 hatalarını hedefler.
- `runtime.rs`: kullanılmayan `Child` importu kaldırıldı.

## Doğrulama

Statik doğrulama yapıldı. Bu ortamda `cargo` bulunmadığı için Rust derlemesi veya gerçek sunucu çalıştırma testi **yapılamadı**.

Yerel deneme: `cd src-tauri && cargo check && cargo test`. İlk hata varsa tam çıktıyı paylaşın.
