# Android launcher icons

These resources are copied into `src-tauri/gen/android/app/src/main/res` by
`ensure_android_project_icon` before every Android build.

Keep `ic_launcher_foreground.png` transparent: it is the adaptive-icon
foreground layer. The launcher supplies the background from
`values/ic_launcher_background.xml`. Using the generic Tauri icon output embeds
the source tile background into the foreground layer, which renders as an inset
double-rounded square on some launchers.

Legacy `ic_launcher.png` / `ic_launcher_round.png` keep the complete brand tile
for Android versions before adaptive icons.

The foreground is derived from `assets/img/icon.png` with the light
`#EFF3F4` tile removed and the book scaled into the adaptive-icon safe area.

`values/strings.xml` keeps the launcher label short (`Epub Tool`); the desktop
product name remains `Epub Tool NewUI` for bundle compatibility.
