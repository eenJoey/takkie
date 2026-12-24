# Takkie (Rust)

De Takkie-app, herschreven van Laravel (PHP) met Livewire naar [Laravel voor Rust](https://laravel.com/rust), met Turbo en Alpine in de browser.

## Lokaal draaien

```bash
cp .env.example .env
docker compose up -d --build
docker compose exec app npm ci
docker compose exec app npm run build
docker compose exec app cargo run -- key:generate
docker compose restart app
```

- App: http://localhost:8000
- Mailpit: http://localhost:8026
- MariaDB: 127.0.0.1:3317 (root / takkie)

Testgebruiker met een huishouden en een voorbeeldlijst (alleen lokaal of TEST, zie `database/seeders/mod.rs`): `docker compose exec app cargo run -- db:seed`.

De herinneringen lopen via de scheduler: `docker compose --profile scheduler up -d`.

## Testen

```bash
docker compose exec app cargo test
docker compose exec app cargo clippy --all-targets
```

## Overstappen vanaf de PHP-app

De Rust-app gebruikt dezelfde tabellen. `takkie migrate` laat bestaande tabellen staan en voegt alleen `rust_sessions`, `rust_cache` en `rust_cache_locks` toe. Neem deze waarden over uit de `.env` van de PHP-app:

- `GOOGLE_CLIENT_ID` en `GOOGLE_CLIENT_SECRET`
- `VAPID_PUBLIC_KEY`, `VAPID_PRIVATE_KEY` en `VAPID_SUBJECT`, anders vervallen de aangemelde apparaten
- de map met profielfoto's, `storage/app/private`

Iedereen moet na de overstap één keer opnieuw inloggen.

Productie: `docker build .` maakt een image met `takkie` (server), `takkie migrate --force` en `takkie schedule:work` (herinneringen).
