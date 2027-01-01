# Nebula Office Spreadsheet

Hoja de cálculo compatible con Excel. Forma parte de **Nebula Office**, una suite de apps en Rust. Sin cuentas y sin nube: tus archivos son tuyos.

Una sola interfaz y un solo motor en Rust para Windows, Linux, macOS, web, Android e iOS.

## Qué hace

- 496 funciones, con nombres en español o en inglés, matrices que se desbordan, `LAMBDA`, `LET` y nombres definidos
- Formatos de número, formato condicional, listas desplegables, celdas combinadas y paneles inmovilizados
- Ordenar, filtrar, buscar y reemplazar, rellenar y gráficos
- Abre y guarda `.xlsx`; importa y exporta CSV

### Qué no hace todavía

- Tablas dinámicas, macros, comentarios, enlaces, imágenes, tablas con nombre y protección de hojas. Si un `.xlsx` lleva algo de esto, la app avisa y no guarda encima sin preguntar
- Funciones de cubo, de internet, `PRONOSTICO.ETS`, Bessel y algunas de bonos

## Descargar

Cada versión se publica en **Releases**. Las compilaciones de cada cambio están en **Actions → Compilar**, en el apartado *Artifacts*.

| Dónde | Archivo |
| --- | --- |
| Windows | `Nebula-Office-Spreadsheet_…_x64-setup.exe` |
| macOS | `.dmg` (Intel y Apple Silicon) |
| Linux | `.deb`, `.rpm` o `.AppImage` |
| Web | `nebula-spreadsheet-web` y abre http://localhost:4323, o el `.zip` en cualquier hosting estático |
| Android | `Nebula-Office-Spreadsheet-android.apk` (64 bits) |
| iOS | Solo simulador, por ahora. En un iPhone se puede usar la versión web e instalarla desde Safari |

La app de macOS no está firmada con una cuenta de Apple: la primera vez hay que permitirla en **Ajustes → Privacidad y seguridad**.

En las apps, los documentos son archivos `.xlsx` normales en `Documentos/Nebula Office/Spreadsheet` (se puede elegir otra carpeta). En la web se guardan en el navegador: no se sincronizan entre dispositivos, así que exporta lo que quieras conservar.

## Actualizaciones

La app busca una versión nueva al abrirse y cada 6 horas. Para ello pregunta a GitHub; no envía nada de tus documentos. Avisa y lleva a la descarga; en la web, avisa cuando su sitio se ha actualizado. Se desactiva desde `Ctrl K` → «Activar o desactivar actualizaciones».

Windows, macOS y Linux (AppImage) pueden instalarla solos si las versiones se publican firmadas: ver [Firmas](#firmas).

## Atajos

| Atajo | Acción |
| --- | --- |
| `Ctrl K` | Buscar documentos, hojas y comandos |
| `Ctrl N` (`Ctrl Alt N` en la web) / `Ctrl O` | Nuevo / abrir |
| `Ctrl S` / `Ctrl Mayús S` | Guardar ya / guardar como |
| `Ctrl Z` / `Ctrl Y` | Deshacer / rehacer |
| `F2` / `Supr` | Editar la celda / vaciarla |
| `F4` | Fijar la referencia: `$A$1`, `A$1`, `$A1` |
| `Alt Intro` | Salto de línea dentro de la celda |
| `Ctrl Intro` | Escribir lo mismo en toda la selección |
| `Alt =` | Autosuma |
| `Mayús F3` | Buscar una función |
| `Ctrl D` / `Ctrl R` | Rellenar hacia abajo / a la derecha |
| `Ctrl Mayús V` | Pegar solo los valores |
| `Ctrl Mayús L` | Poner o quitar el filtro |
| `Ctrl ;` / `Ctrl Mayús ;` | Fecha / hora de ahora |
| `Ctrl 1` | Formato de número |
| `Ctrl B` `I` `U` `5` | Negrita, cursiva, subrayado, tachado |
| `Ctrl RePág` / `Ctrl AvPág` | Hoja anterior / siguiente |
| `Ctrl F` / `Ctrl H` | Buscar / reemplazar |
| `Ctrl P` | Imprimir o guardar como PDF |

En Mac, `⌘` en lugar de `Ctrl`.

## Desarrollo

Hace falta Rust, Node 20+ y `rustup target add wasm32-unknown-unknown`.

```sh
npm install
npm run web         # versión web en http://localhost:4323
npm run app         # app de escritorio en desarrollo
npm run app:build   # instaladores para el sistema actual
cargo test -p sheet-core
cargo test -p nebula-spreadsheet --lib
```

Para publicar la web basta con subir `dist/` a cualquier hosting estático con HTTPS; también se puede instalar como app desde el navegador. `nebula-spreadsheet-web --lan` la abre a tu red local.

Linux desde cualquier sistema con Docker:

```sh
npm run build
docker build -f packaging/linux.Dockerfile --output release/linux .
```

### Móvil

- **Android:** Android Studio con SDK y NDK instalados, y `ANDROID_HOME` y `NDK_HOME` definidos. Después `npx tauri android init`, `node packaging/android.mjs` y `npx tauri android build --debug --apk`.
- **iOS:** solo en un Mac con Xcode. Después `npx tauri ios init` y `npx tauri ios dev`. Para un iPhone real hace falta firmar con una cuenta de Apple.

### Publicar una versión

Crea un tag y GitHub hace el resto: pone esa versión, compila todas las plataformas y publica los archivos en **Releases**.

```sh
git tag v0.1.0
git push origin v0.1.0
```

Con un sufijo, como `v0.2.0-beta.1`, se marca como versión preliminar. Si falla Windows, Linux, macOS, la web o Android no se publica nada; iOS se añade a la versión cuando termina. Para ensayar, lanza **Actions → Compilar → Run workflow** con una versión: crea un borrador que solo ve el equipo.

### Firmas

- **Android**, obligatoria para publicar: secretos `ANDROID_KEYSTORE_BASE64` y `ANDROID_KEYSTORE_PASSWORD` (alias `nebula-office`). Con la variable `ANDROID_HUELLA` (SHA-256 del certificado) se comprueba que la clave no cambia nunca.
- **Actualizaciones automáticas**, opcional: secretos `TAURI_SIGNING_PRIVATE_KEY` y `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, y la clave pública en `plugins.updater.pubkey` de `desktop/tauri.conf.json`. Si se pierde la privada, las apps instaladas no podrán volver a actualizarse solas.

## Estructura

- `crates/core`: motor (fórmulas, formatos, archivos `.xlsx`), compilado a WebAssembly
- `crates/server`: servidor web con la interfaz incrustada
- `desktop`: app nativa con Tauri (escritorio y móvil)
- `ui`: interfaz compartida

## Licencia

[AGPL-3.0](LICENSE), como el resto de Nebula Office. Puedes usar, modificar y compartir este programa; si distribuyes una versión modificada o la ofreces como servicio web, tiene que llevar la misma licencia y su código.

Es una versión modificada de Spreadsheet, de The Everything Project (Puter Technologies Inc.). Los detalles están en [NOTICE.md](NOTICE.md).
