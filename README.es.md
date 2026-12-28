# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Español** · [Wiki](https://github.com/cmagnani/turing-screen-design/wiki)

Turing Screen Design es un editor independiente para Linux que permite crear temas para [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Desarrollado en Rust con GTK4, ofrece plantillas de inicio, una cinta de 10 pestañas, formas vectoriales, capas de imagen, fondos degradados con efectos, 42 métricas más sensores personalizados, vista previa simulada y en vivo en Linux, exportaciones reeditables sin pérdidas e **Instalar y probar** directamente en Turing Smart Screen Python.

## Funciones

- Los 11 tamaños de pantalla compatibles con Turing Smart Screen Python 3.10.0, en vertical y horizontal, con vista previa circular y área visible de 9,2″.
- **6 plantillas iniciales** (**Archivo → Plantillas…**) que superan todas las comprobaciones de exportación (3,5″ vertical, dos 3,5″ horizontal, 5″ horizontal, 2,1″/2,8″ redonda y 9,2″ horizontal).
- **42 métricas integradas** de CPU (incluida carga 1m/5m/15m), GPU (VRAM usada/total/%, frecuencia, FPS), RAM, Swap, disco, red (tasas, totales, Ping), reloj, tiempo activo y **Clima** (temperatura, sensación, humedad, estado, actualización), además de **sensores personalizados (`CUSTOM`)**.
- **Metadatos del tema y opciones avanzadas**: configuración de **Autor** y **LED RGB** (`RGB_LED`) en **Ver → Tema**, además de **Ancho mín.** de texto, **Dirección inversa** en barras y opciones radiales de **Segmentos**, **Separación**, **Extremos redondeados**, **Desplazamiento** y **Recorte**.
- **Pestaña Dibujo y capas de imagen**: formas vectoriales (**Cuadrado**, **Círculo**, **Línea**) con relleno, grosor (1–64 px), opacidad, radio de esquina y 12 muestras, además de capas PNG/JPEG/SVG (`STATIC_IMAGES`).
- **Estilo y efectos de fondo**: sólido, degradado lineal (con ángulo) o radial, oscurecer (%) y desenfoque (px).
- Cinta contraíble de 10 pestañas con inserción por clic o arrastre, selección por rectángulo, **Cuadrícula** y **Ajustar** (4/8/10/16 px), copiar/pegar y copiar/pegar estilo, alineación/distribución, **Capas** jerárquicas con renombrado en línea y **Ocultar/Bloquear**, y **Deshacer / Rehacer** de 50 pasos.
- Panel **Ajustes del bloque**: texto de etiqueta en línea, selector de estilo, catálogo con búsqueda de 38 fuentes integradas con vista previa, tamaño fijo (1–128 px) o **Auto**, anclaje de 9 posiciones, selector RGB completo, **Paleta del fondo** automática (5 colores dominantes), cuentagotas y **Opciones avanzadas** desplegables.
- Modo **Vista previa** con escenarios **En reposo**, **Bajo carga**, **Valores máximos** y **En vivo (Linux)**, **Contornos** opcionales al editar y **Comprobación del tema** en vivo.
- Guardado manual (**Guardar** / **Ctrl + S**, **Guardar como…** / **Ctrl + Mayús + S**) con indicador **(Modificado)** y confirmación ante cambios sin guardar, proyectos **Recientes** (hasta 8), cambio de nombre, exportaciones reeditables con `theme.turing-project` e **Instalar y probar**.

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Desde la raíz del repositorio, ejecuta el siguiente comando.

```sh
cargo run --locked
```

También puedes pasar un archivo `.turing-project`, un archivo `theme.yaml` o una carpeta de tema como argumento (o abrirlos directamente desde el gestor de archivos).

## Crear, exportar y probar un tema

1. Empieza desde **Archivo → Plantillas…** o elige el tamaño y la orientación en **Vista → Pantalla**, luego suelta un fondo PNG/JPEG o configura el estilo en **Vista → Estilo de fondo**.
2. Inserta **Texto**, **Añadir imagen** (PNG, JPEG, SVG), mediciones, **Sensor personalizado** o formas de **Dibujo** por clic o arrastre. Personalízalos en **Ajustes del bloque** (**Paleta del fondo**, cuentagotas, **Opciones avanzadas**).
3. Coloca los elementos con selección por rectángulo, **Vista → Cuadrícula**, el portapapeles de **Inicio**, **Organizar**, **Geometría (px)** y **Capas** (ocultar/bloquear, agrupar, renombrar). Usa **Ctrl + rueda del ratón** para zoom, **Espacio + arrastrar** para desplazar y **Deshacer / Rehacer** (`Ctrl + Z` / `Ctrl + Mayús + Z`).
4. Activa **Contornos** en **Vista** si te resulta útil al editar y pulsa **Vista previa** para revisar **En reposo**, **Bajo carga**, **Valores máximos** o **En vivo (Linux)**. Resuelve las alertas de **Comprobación del tema**.
5. Pulsa **Exportar** para generar `theme.yaml`, `background.png` y `theme.turing-project` (las formas se integran en `background.png` y siguen siendo editables en `theme.turing-project`), o usa **Archivo → Instalar y probar** tras configurar la carpeta de Turing Smart Screen Python en **Ajustes**.

Para retomar una exportación sin modificar o partir de un tema existente, abre su `theme.yaml`, su `theme.turing-project` o arrastra su carpeta al lienzo. El editor deduce el nombre del proyecto a partir de la carpeta (o del archivo YAML) y no guarda ningún `.turing-project` hasta que pulses **Guardar** (**Ctrl + S**) o **Guardar como…** (**Ctrl + Mayús + S**).

## Ajustes y actualizaciones

La pestaña **Archivo** reúne el menú rápido **Colores** (**Arcilla**, **Salvia**, **Pizarra**) y **Ajustes**, donde puedes elegir el idioma, el tema de color, el tamaño y la orientación predeterminados, la **Fuente predeterminada** (con vista previa), el tamaño de fuente, el color predeterminado y la **Carpeta de Turing Smart Screen Python**. La interfaz está disponible en español, inglés, francés y alemán (siguiendo el idioma del sistema, inglés como respaldo). Si eliges el idioma manualmente, el cambio se aplica al reiniciar.

Pulsa **Acerca de** en la esquina superior derecha de la barra de acceso rápido para consultar la versión instalada, la compatibilidad (`Turing Smart Screen Python 3.10.0`) y el enlace al repositorio. El editor comprueba GitHub automáticamente al iniciarse y muestra un punto indicador y un aviso ocultable con el enlace **Ver versión** cuando hay una versión más reciente.

Para la documentación completa, consulta la [Wiki multilingüe del proyecto](https://github.com/cmagnani/turing-screen-design/wiki).
