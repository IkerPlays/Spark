# Spark

Motor de desarrollo de juegos open source. / Open source game engine.

**Descargas / Downloads:** [Releases](https://github.com/IkerPlays/Spark/releases)

| Plataforma | Descarga | Actualización desde la app |
|---|---|---|
| Windows x64 | `Spark-windows-x86_64-setup.exe` o `.zip` | Abre el instalador |
| macOS (Intel + Apple Silicon) | `Spark-macos-universal.pkg` o `.zip` | Abre el instalador |
| Linux x64 | `Spark-linux-x86_64.tar.gz` | Se reemplaza solo |
| Android arm64 | `Spark-android-arm64.apk` | Abre el instalador (requiere la firma de abajo) |
| iOS arm64 | `Spark-ios-arm64-unsigned.ipa` | AltStore o descarga manual |

Los binarios no están firmados con certificados de Windows ni Apple: el sistema
mostrará un aviso al abrirlos. El IPA hay que firmarlo (AltStore, Sideloadly o Xcode).
/ Binaries are not signed with Windows or Apple certificates.

## Versiones / Versioning

La versión (`X.Z.Y`) y el canal están en `Cargo.toml`. Los cambios no se compilan solos:
GitHub Actions compila las 5 plataformas cuando el último commit de un push a `master` lleva
la marca `[release]` (o al pulsar «Run workflow») y, si todas pasan y la versión es nueva:

| `channel` | Release | Tag | Rama |
|---|---|---|---|
| `stable` | Spark v.X.Z.Y | `vX.Z.Y` | crea o avanza `X.Z` |
| `devbuild` | Spark devbuild v.X.Z.Y | `devbuild-vX.Z.Y` | — |

## Firma de Android

Para que un APK nuevo se instale encima del anterior, añade los secrets
`ANDROID_KEYSTORE_BASE64` y `ANDROID_KEYSTORE_PASSWORD` (alias `spark`):

```sh
keytool -genkeypair -keystore spark.keystore -alias spark -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 spark.keystore   # valor de ANDROID_KEYSTORE_BASE64
```

Guarda el keystore en un lugar seguro y nunca lo subas al repo.

## Desarrollo / Development

```sh
cargo run
cargo test
```

En Linux: `libxkbcommon-dev libwayland-dev libasound2-dev`.

## Web

La web está en `web/` (HTML estático). En Netlify, importa este repo: `netlify.toml`
ya indica la carpeta a publicar. Es una sola página (`web/index.html`) con rutas limpias: `/download`, `/wiki`…
Al publicar una versión, actualiza las secciones de cambios y hoja de ruta.

## Licencia / License

MIT

La interfaz usa la fuente [Inter](https://github.com/rsms/inter), bajo la SIL Open Font License (`assets/fonts/OFL.txt`).
