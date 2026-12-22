# Traspaso: dónde quedó el trabajo y qué sigue

Escrito el 2026-11-17 por Claude (Fable 5.2) a petición del usuario, para que
otra IA o sesión pueda continuar. Leer junto con `CLAUDE.md`, `ROADMAP.md`,
`replica/features.csv` y `replica/build-log.md`.

## Encargo del usuario

"Termina todas esas implementaciones que hacen falta y haz el hito 6."
Instrucciones posteriores del usuario, todas vigentes:

1. Si Codex se queda sin tokens, **Claude implementa directamente**. Codex
   agotó su cuota el 2026-11-17 ~02:46 UTC (decía renovarse a las 4:15 AM).
   Mientras tenga cuota se le sigue delegando (regla de `CLAUDE.md`).
2. **Los botones son iconos, no palabras**; el nombre aparece como tooltip al
   pasar el ratón. Pestañas de navegación, nombres de páginas/capas/estados y
   valores siguen siendo texto (interpretación de Claude, no confirmada).

## Plan en cinco paquetes

| # | Paquete | Estado |
| --- | --- | --- |
| 1 | Editor base: identidad, operaciones nuevas, recorte de marcos, inspector editable, iconos, zoom/pan, flechas, preferencias, recuperación | **hecho** (fusionado; ver abajo) |
| 2 | Pluma, edición de trazados, claves de morph en la UI, curvas Bézier editables, trazo (`stroke`) | **implementado, pendiente de prueba real** (rama `codex/paths-and-strokes`) |
| 3 | Tipografía (render de texto con parley + fuentes del sistema, herramienta de texto) e imágenes (assets PNG/JPEG dentro del `.dsg`) | **A, B, C y D implementadas, pendiente de prueba real** (rama `codex/text-and-images`) |
| 4 | Auto layout y restricciones, componentes/variantes/instancias, estilos locales, pantalla S03, cobertura MCP e importación Figma de todo ello | **A–D implementadas y probadas en la app** con entrada simulada; pendiente de prueba real (rama `codex/layout-components`) |
| 5 | **Hito 6**: benchmark de hardware, empaquetado, onboarding de forks, revisión de release | **hecho en `codex/layout-components`**; el benchmark revela que la interfaz no escala (ver abajo) |

Los encargos redactados para Codex (paquete 1 completo y la sección del
inspector) están en el directorio temporal de la sesión y pueden perderse; su
contenido esencial está resumido aquí.

## Paquete 1: estado exacto

Rama: `codex/editor-foundations` (sale de `main` en `f9ab639`).

Hecho y verificado con `scripts/verify.ps1` en verde (commit `31ec11f`):

- `designer_engine::identity` (nombre, directorio de datos, prefijo del pipe,
  `DESIGNER_DATA_DIR`).
- Operaciones `set_corner_radius`, `set_visible`, `set_locked`,
  `reorder_node`, `set_clips_content`, expuestas por MCP.
- `NodeKind::Frame { clips_content }`, recorte en render y hit-test, esquema
  `.dsg` v4 (lee v1 a v3).

Hecho después (commits `77d39d5` y `8421e94`; `scripts/verify.ps1` completo
en verde sobre `8421e94`):

- Inspector editable (`inspector.rs`, `shell/inspector_view.rs`,
  `text_field.rs`, `text_field/view.rs`): nombre, X, Y, ancho, alto, radio,
  opacidad, relleno (`#RRGGBB[AA]`, `#` opcional), visible, bloqueada, recortar.
  Probado en la app real: escribir ancho + Enter redimensiona, valor inválido
  se revierte con mensaje, pegar color funciona, Ctrl+Z deshace.
- Overrides por estado de prototipo desde el inspector (pruebas unitarias; **no
  probado en la app**).
- Iconos (`icons.rs`, 46 SVG propios servidos por `AssetSource`), `icon_button`
  y `command` con tooltip en `shell.rs`. Vistos en captura: barra de
  herramientas, capas, inspector y línea de tiempo.
- Lista de capas en una línea con ojo/candado; subir/bajar en la cabecera.
- Zoom y desplazamiento (`canvas.rs`: `zoom_by`, `zoom_to`, `pan`, `fit`;
  `shell.rs`: Ctrl+rueda, rueda, botón central, Espacio+arrastre, Ctrl+0/1/+/-,
  controles en la barra y en el árbol de accesibilidad). Probado en la app:
  Ctrl++ y "Alejar" cambian el porcentaje. Exactitud probada: a 195 % un
  arrastre de 250×125 px crea un rectángulo de 128×64 unidades. **Sin
  probar**: Ctrl+rueda, pan con botón central y Espacio+arrastre, mover a
  zoom distinto de 100 %, pantalla estrecha.
- Tab confirma los campos del inspector (blur diferido con `window.defer`);
  probado con Ancho=77 + Tab. Tras "Ajustar" la etiqueta de zoom muestra el
  porcentaje correcto (probado: 100 %).

Commits posteriores (`4c7bcfe`, `5613885` y el arreglo del temporizador):

- Preferencias versionadas en `<data_dir>/preferences.json` (tema, línea de
  tiempo, tamaño de restauración, 10 recientes). Recientes en Documentos;
  Agentes muestra el pipe y los comandos de `designer-mcp`. **Probado en la
  app**: tema y tamaño sobreviven al reinicio; Guardar como añade recientes;
  Tab+Abajo+Intro abre un reciente.
- Flechas con alcance por foco (contextos `VerticalList` y `TabList`, un
  `FocusHandle` por elemento). **Probado**: capas (Abajo/Fin), recientes,
  secciones (Izquierda con vuelta) y paneles estrechos (Derecha); dentro de un
  campo, Inicio/Derecha/Fin mueven el cursor sin cambiar sección ni capa.
  También probados después: estados del prototipo, secuencias y claves de la
  línea de tiempo, overrides por estado desde el inspector, desplazamiento con
  la rueda y mover a 156 % (X 24→126 con el objeto bajo el puntero).
- Recuperación. **Probado tras matar el proceso**: aviso "Hay una sesión
  recuperable" con Recuperar/Descartar/Dejar intacta; Recuperar devuelve el
  cambio como no guardado y borra la copia vieja solo después de escribir la
  nueva; cerrar con Descartar borra la copia. **Sin probar**: aviso de copia
  dañada.
- Fallo grave encontrado en la prueba real y corregido: el bucle de
  autoguardado usaba `tokio::time::sleep` en el ejecutor de GPUI y **la app
  abortaba al arrancar** aunque `verify.ps1` estaba en verde. Lección: probar
  siempre el binario antes de dar por bueno un cambio del shell.

Problemas abiertos conocidos:

1. ~~`RefCell already borrowed` y primer fotograma vacío al arrancar~~:
   resuelto el 2026-12-21. Eran dos causas: UIA bombeaba un `WM_PAINT`
   anidado, y la GPU se creaba en el hilo de la interfaz (13–17 s en release).
2. ~~Clic en la X~~: el usuario lo probó con un clic real y funciona; el
   fallo era de la entrada simulada.
3. ~~La etiqueta de zoom muestra "—"~~: resuelto (el repintado se pedía
   durante el dibujo, y GPUI lo ignora).
4. ~~Entrada real~~: el usuario probó con teclado latinoamericano y ratón
   reales Ctrl+rueda, Ctrl+= / Ctrl+- / Ctrl+0 / Ctrl+1, pan con botón
   central y con Espacio+arrastre, tildes muertas y ñ en los campos. Todo
   funciona.
5. ~~Atajos sin respuesta tras cerrar la línea de tiempo con el foco dentro~~:
   resuelto devolviendo el foco al shell al ocultarla; probado (clic en
   1000 ms, Ctrl+T, Ctrl+Mayús+L cambia el tema sin otro clic).

Paquete 1 terminado y fusionado en `main`. Sin puntos abiertos.

## Paquete 2: primer corte

- `Operation::SetPath` reemplaza la geometría normalizada de un nodo Path sin
  cambiar sus bounds. La validación transaccional conserva la atomicidad,
  rechaza otros tipos de nodo y evita cambios de topología incompatibles con
  claves morph existentes. El discriminador aparece en la lista de capacidades
  usada por MCP.
- `cargo test --locked -p designer-core`: 27 pruebas pasaron.
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify.ps1`:
  pasó; 142 pruebas, 3 pruebas GPU ignoradas por requerir hardware; fmt,
  clippy, doctests y rustdoc pasaron.
## Paquete 2: estado (rama `codex/paths-and-strokes`, fusionado)

Commits `53b2809` (A: trazo, `ConvertToPath`, `Easing::CubicBezier`, `.dsg`
v5), `ca657d0` (B: pluma, modo de edición de trazados, trazo en el
inspector) y `fe9d6bc` (C: canal "Forma" con claves de morph, editor de curva
Bézier, y correcciones de la prueba en la app). Codex agotó la cuota a mitad
de C (se renovaba hacia las 5:54 PM del 2026-11-17); Claude lo terminó.
`verify.ps1` verde: 161 pruebas, 3 de GPU ignoradas.

Probado en la app con entrada simulada (detalle en `build-log.md`): pluma
(clic, arrastre, cerrar, Intro), edición de puntos y manejadores con Ctrl+Z,
Supr, Escape, convertir rectángulo redondeado, claves de forma en 0/1000 ms
con edición en el lienzo e interpolación a 500 ms, arrastre de la curva y
campos x1..y2.

Decisiones tomadas en la revisión:

- Trazo por defecto gris medio `#8C8C8C` (visible en lienzo oscuro y marcos
  claros). Grosor vacío = sin trazo, igual que el color vacío.
- En previsualización de animación solo se edita en el lienzo un trazado con
  clave de forma justo en el cabezal; mover el cabezal recarga o cierra la
  edición.
- Con pista de morph, editar no cambia los límites (se recorta a los límites
  base) y no se pueden borrar puntos.
- Botones de propiedad (X, Y, Ancho, Alto, Opacidad, Forma) y de claves siguen
  siendo texto: son nombres y valores, no acciones.

Pendiente (se fusionó el 2026-12-21 con el visto bueno del usuario):

1. Prueba con entrada real del usuario (lista corta en el informe del chat).
2. ~~Tooltips del inspector~~: sí funcionan. El fallo era de la entrada
   simulada, que hace salir el puntero de la ventana; con `WM_MOUSEMOVE`
   directos salen todos.
3. La altura fija de la línea de tiempo (`TIMELINE_HEIGHT` 292) obliga a
   desplazar para ver el editor de curva.
4. Los identificadores de accesibilidad de la línea de tiempo (6000–6023)
   están escritos a mano en `accessibility.rs`; convendría pasarlos a
   constantes.
5. La facilidad de las transiciones de prototipo no tiene editor (no había UI
   previa).

## Paquete 3: estado (rama `codex/text-and-images`, sale de `codex/paths-and-strokes`, fusionado)

Commits: `c5724b5` (A: `TextStyle`, nodos `Image`, `AddImageAsset`/`SetText`/
`SetTextStyle`/`SetImageScaleMode`, `.dsg` v6 con `assets/<sha256>.<ext>`,
`TextMeasurer` en la sesión, estilos de texto de Figma), `4f6842e` (B: texto
con parley 0.13 y fuentes del sistema, imágenes con rellenar/ajustar/estirar,
medidor registrado en la sesión de la GUI), `048427a` (C1–C3: inspector de
texto e imagen, insertar imagen con botón, Ctrl+Mayús+K y soltar archivos,
arrastre en etiquetas de campos numéricos y flechas ↑/↓), `8f8cd76` (C4:
herramienta de texto con edición en el lienzo). Codex hizo A y casi todo B;
se quedó sin cuota y Claude terminó B y escribió C. `verify.ps1` verde: 190
pruebas (más la de GPU con `-Gpu`).

Probado en la app con entrada simulada (detalle en `build-log.md`).

Pendiente del paquete 3:

1. Prueba con entrada real del usuario (lista corta en el informe del chat).
2. ~~Tooltips del inspector~~: sin defecto (ver paquete 2).
3. Sección D hecha (`af439a0` y el commit siguiente): catálogo público de
   Google Fonts sin clave, descarga a `<datos>/fonts`, fuentes incrustadas
   en `fonts/<sha256>.ttf` del `.dsg`, buscador en la fila «Fuente». El
   catálogo no es una API documentada: si cambia, `parse_catalog` falla y se
   usa la copia en caché.
4. Las variantes descargadas se incrustan todas (Roboto ≈ 18 archivos); se
   podría limitar a los pesos usados.
5. Observaciones no reproducidas: una vez el primer clic con la herramienta
   de texto no mostró lo escrito; una vez el título siguió con «•» tras
   Guardar como.
6. MCP: las operaciones nuevas ya están en las capacidades, pero no hay
   herramienta MCP específica para insertar imágenes desde un archivo.

## Paquete 4: estado (rama `codex/layout-components`, sale de `codex/text-and-images`, fusionado)

Commits: `f4c4e0a` y `65b0dbe` (A: auto layout y restricciones; probado en la
app con entrada simulada), `561b89d`, `6e38f6f`, `236e6f8` (B: componentes,
variantes e instancias), `4e4fdc1`, `c20e7f9` (C: estilos locales y pantalla
Componentes S03), `c6803a6` (D: importación Figma de todo ello y capacidades
MCP). Formato en `docs/layout-format.md` y `docs/components-format.md`
(esquema 7). `verify.ps1` verde.

Implementado por Claude: Codex se quedó sin cuota y después dejó de ofrecer
`gpt-6-astra` a la cuenta (catálogo: gpt-reserve, gpt-6-luna,
gpt-5.6-terra, gpt-5.6-luna). Decidir con el usuario si se delega en otro
modelo; `CLAUDE.md` sigue pidiendo Astra.

Pendiente del paquete 4:

1. Probado en la app el 2026-12-21 (ver `build-log.md`). Los tres
   detalles de usabilidad que salieron están arreglados y vistos en la app
   (`e2fb68c` y el commit siguiente): las capas dentro de una instancia
   muestran la geometría como texto y no ofrecen restricciones ni arrastre;
   una variante nueva desplaza a la derecha, en la misma transacción, las
   capas de su fila que el conjunto taparía; en capas un icono distingue
   principal/conjunto (componente) de instancia (rombo hueco).
2. Reordenar arrastrando dentro de un auto layout; ajuste de línea (wrap).
3. Las instancias se reconstruyen en cada transacción: medir el coste con
   muchos componentes en el benchmark del paquete 5.
4. Prueba con entrada real del usuario (paquetes 2, 3 y 4).

## Paquete 5 (hito 6): estado (misma rama, fusionado)

- Benchmark: `designer --benchmark N [--frames N] [--report F]`
  (`crates/designer/src/benchmark.rs`, `shell/benchmark_run.rs`, escena en
  `designer_core::benchmark`). Resultados en `docs/benchmark.md` y
  `replica/benchmarks/`. Primera medición: 116 ms de intervalo medio con
  1.000 capas y 784 ms con 5.000, limitado por la interfaz. Arreglado (panel
  de capas virtualizado con `uniform_list`, árbol de accesibilidad cacheado
  por generación+revisión+snapshot, subir/bajar solo para la selección):
  ahora 7 ms hasta 1.000 capas y 19 ms con 5.000, limitado por la
  codificación del lienzo.
- `scripts/package.ps1` escrito y revisado (sintaxis e inventario de
  licencias); **no se ha ejecutado** (regla del usuario). Textos estándar en
  `licenses/`. `designer.exe` release sin consola (comprobado en la
  cabecera PE).
- Guía de fork (`docs/forking.md`), procedimiento (`docs/releases.md`) y
  revisión (`replica/release-review.md`: no publicable todavía).
- MCP probado contra el release (tienda de ejemplo con fotos e interacciones;
  ver build-log). Arreglado: la vista previa no pasaba los eventos a las capas
  padre. El archivo de prueba quedó en el scratchpad de la sesión, fuera del
  repo.
- Pulido visual hecho (ver build-log). Pendiente de rendimiento: caché de la escena
  Vello cuando solo se mueve la vista (escenas de 5.000+ capas).

Regla nueva del usuario (2026-12-16): no prepararle ejecutables ni zips salvo
que los pida; compilar para probar sí.

Logo y splash (2026-12-21, a petición del usuario): `assets/logo.svg` es la
fuente; `examples/app_icon.rs` genera `logo.ico`; `shell/splash.rs` cubre la
ventana mientras se prepara la GPU y se salta con un clic o una tecla.

Primera prueba del usuario (2026-12-21): `Esc` no salía de los puntos porque el
lienzo conservaba siempre el foco y el contexto de tecla `TextField`; ahora
solo mientras se escribe. Añadido a petición suya: páginas (crear, renombrar,
borrar; `shell/pages_view.rs` y operaciones `*_page`) y paneles ajustables
(`shell/panels.rs`, tamaños en `preferences.json`). Límite conocido: la vista
previa solo crea interacciones desde el estado inicial; encadenar estados o
cerrar con otra capa requiere MCP (`set_prototype`).

La pantalla Componentes (S03) pasó a ser un panel plegable bajo Propiedades
(`Shell::inspector_column`), a petición del usuario. Los componentes siguen
siendo de cada documento: no hay biblioteca compartida entre archivos.

## Decisiones de diseño para los paquetes siguientes

- **2**: `Node.stroke: Option<{color,width}>`; `SetPath` y `ConvertToPath`;
  pluma con clic (línea) y arrastre (cúbica); con claves de morph se bloquean
  los cambios de topología; `Easing::CubicBezier{x1,y1,x2,y2}` editable
  arrastrando dos manejadores.
- **3**: `Text { content, style }` (familia, tamaño, peso, cursiva,
  interlineado, tracking, alineación, modo de tamaño); medición fuera de
  `designer-core` y límites resultantes guardados en la operación; imágenes
  como entradas `assets/<sha256>.<ext>` del ZIP, solo PNG/JPEG, con límites.
- **3, sección D (pedida por el usuario el 2026-11-18)**: fuentes de un
  catálogo en línea tipo Google Fonts además de las del sistema. Ideas de
  diseño, por confirmar al redactar el encargo: catálogo descargado bajo
  demanda (sin clave de API si es posible; licencias OFL/Apache), caché por
  usuario en el directorio de datos, la fuente usada se incrusta en el `.dsg`
  como asset (`fonts/<sha256>.ttf`) para que el archivo se vea igual en otro
  equipo, y la red solo se toca cuando el usuario abre el catálogo o elige
  una fuente. Va después de B y C (render y herramienta de texto).
- **3, sección C (pedido del usuario el 2026-11-18)**: además de la
  herramienta de texto y el inspector de texto/imagen, los campos numéricos
  del inspector se ajustan arrastrando: mantener pulsado sobre el campo (o su
  etiqueta) y mover a la derecha sube el valor poco a poco, a la izquierda lo
  baja; un solo paso de deshacer por arrastre; Mayús acelera y Alt afina; un
  clic sin mover sigue entrando a editar el texto.
- **Pulido visual final (pedido del usuario el 2026-11-18)**: hecho el
  2026-12-21 (niveles de superficie `app`/`chrome`/`panel`/`raised`, sombra
  suave en lo elevado, selección de lista con tinte `selected_soft`, títulos
  en seminegrita, estado al final de la barra de herramientas). Pedido
  original: "todo se ve muy
  plano". Al terminar el paquete 5 (antes de la revisión de release), una
  pasada de diseño sobre toda la interfaz: jerarquía, profundidad (capas,
  sombras suaves, separadores), estados hover/pulsado/foco, espaciado y
  tipografía de la UI. Se trabaja sobre `theme.rs` y los tokens, sin cambiar
  el comportamiento.
- **4**: los componentes son nodos normales en las páginas (`Component`,
  `ComponentSet`) y las instancias los referencian con overrides por id de
  nodo origen, para reutilizar todas las operaciones existentes; auto layout
  resuelto dentro de la transacción (los límites guardados ya están
  resueltos); estilos locales a nivel de documento.
- **5 (hito 6)**: benchmark por la ruta real de composición con escenas de
  100/1.000/5.000 nodos, publicando media/p95/p99/máximo y fotogramas
  perdidos con adaptador y driver, sin afirmar "60 FPS" a secas;
  `scripts/package.ps1` (zip con ejecutables, licencias, avisos de terceros,
  SHA-256, sin consola en release); guía de fork basada en `identity`; revisión
  de release sin publicar ni etiquetar nada.

## Cómo trabajar aquí

- Verificación: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify.ps1`.
- Codex: `codex-companion.mjs task --background --write --fresh --model gpt-6-astra --effort high --prompt-file <archivo>`.
  Lecciones de esta sesión: lanzarlo siempre con `--background` (en primer
  plano se corta a los 10 minutos), darle **una sección por encargo** (con
  encargos grandes devuelve trabajo parcial), y avisarle de que su sandbox no
  puede abrir ventanas. No hace commits; los hace Claude.
- Probar la app: compilar `cargo build --locked -p designer`, lanzar
  `target\debug\designer.exe --size 1440x900 --select 3` con
  `DESIGNER_DATA_DIR` apuntando a una carpeta temporal, y manejarla con UI
  Automation (`System.Windows.Automation`) y capturas de la ventana.
- Queda un worktree temporal de `main` registrado en Git dentro del directorio
  temporal de la sesión; `git worktree prune` lo limpia si la carpeta ya no
  existe.
