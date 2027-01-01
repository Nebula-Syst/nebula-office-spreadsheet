// Pone en el proyecto de Android que genera Tauri lo que añade esta app.
// Uso, después de `npx tauri android init`: node packaging/android.mjs
import { copyFileSync } from "node:fs";

copyFileSync("packaging/android/MainActivity.kt", "desktop/gen/android/app/src/main/java/com/nebulasyst/office/spreadsheet/MainActivity.kt");
