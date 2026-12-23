# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Español**

Turing Screen Design es un editor independiente para Linux que permite crear temas para [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Desarrollado en Rust con GTK4, ofrece una cinta con pestañas, escenarios de vista previa simulados, comprobación de exportación en tiempo real y exportaciones que pueden volver a editarse sin pérdidas.

## Funciones

- Los 11 tamaños de pantalla compatibles con Turing Smart Screen Python 3.10.0, en vertical y horizontal, con vista previa circular para pantallas redondas.
- 23 mediciones de CPU, GPU (incluida la VRAM usada), memoria, disco, red, reloj y tiempo activo, con estilos compatibles de valor, barra, círculo o gráfico histórico.
- Cinta contraíble con inserción de bloques por clic o arrastre, geometría precisa, alineación, distribución uniforme, **Capas** jerárquicas contraíbles con cambio de nombre directo, agrupación y opción para deshacer.
- Panel **Ajustes del bloque**: texto de etiqueta en línea, selector de estilo, catálogo con búsqueda de 38 fuentes integradas, tamaño automático o fijo (1–128 px), anclaje de texto de 9 posiciones, selector de color RGB y visibilidad de fondo o etiqueta.
- Modo **Vista previa** con escenarios **En reposo**, **Bajo carga** y **Valores máximos**, **Contornos** opcionales al editar y **Comprobación del tema** en vivo (incluida la zona visible en pantallas redondas y de 9,2″).
- Guardado automático en archivos `.turing-project`, cambio de nombre del proyecto, apertura directa desde la terminal o el gestor de archivos y exportaciones reeditables con `theme.turing-project`.

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Desde la raíz del repositorio, ejecuta el siguiente comando.

```sh
cargo run --locked
```

También puedes pasar un archivo `.turing-project`, un archivo `theme.yaml` o una carpeta de tema como argumento (o abrirlos directamente desde el gestor de archivos).

## Crear y exportar un tema

1. Elige el tamaño y la orientación de la pantalla en **Vista → Pantalla** y suelta un fondo PNG o JPEG sobre el lienzo (o haz clic en **Fondo** en **Inicio** o **Esenciales**).
2. Inserta bloques de **Texto** y medición desde **Esenciales** o las pestañas de categorías haciendo clic (centrado) o arrastrándolos al lienzo. Personalízalos en **Ajustes del bloque** a la derecha, o despliega **Arrastrar estilos y colores** para soltar estilos y muestras directamente sobre un bloque.
3. Coloca los elementos con **Organizar** (o **Inicio → Disposición**), **Geometría (px)** y las **Capas**. Usa **Ctrl + rueda del ratón** para hacer zoom, **Espacio + arrastrar** para desplazar la vista y los controles de zoom (**−**, porcentaje, **+**, **Ajustar**) en **Inicio** o **Vista**.
4. Activa **Contornos** en **Vista** si te resulta útil al editar, y pulsa **Vista previa** en la barra de acceso rápido, **Inicio** o **Vista** para revisar **En reposo**, **Bajo carga** y **Valores máximos**. Resuelve las alertas que muestre **Comprobación del tema** en la cabecera.
5. Si quieres, usa **Renombrar** en **Archivo** o **Inicio** para dar nombre al proyecto, luego pulsa **Exportar** o suelta una carpeta de destino sobre ese botón. Los proyectos con nombre se exportan a una subcarpeta con su nombre (añadiendo `-2`, `-3`, … si ya existe); los proyectos sin nombre usan `turing-design-…`. La carpeta incluye `theme.yaml`, `background.png` y una copia `theme.turing-project` verificada con sumas SHA-256. Para instalar el tema, selecciona la carpeta `res/themes` de Turing Smart Screen Python como destino.

Para retomar una exportación sin modificar o partir de un tema existente, abre su `theme.yaml`, su `theme.turing-project` o arrastra su carpeta al lienzo. Las exportaciones intactas de Turing Screen Design se reabren como una copia editable exacta; los temas externos o modificados se importan desde YAML con un resumen de los elementos omitidos.

## Ajustes y actualizaciones

La pestaña **Archivo** reúne el menú rápido **Colores** (**Arcilla**, **Salvia**, **Pizarra**) y **Ajustes**, donde puedes elegir el idioma, el tema de color y los valores predeterminados de tamaño y orientación para proyectos nuevos. La interfaz sigue el idioma del sistema y está disponible en español, inglés, francés y alemán (inglés en otros idiomas). Si eliges el idioma manualmente, el cambio se aplica al reiniciar.

Pulsa **Acerca de** en la esquina superior derecha de la barra de acceso rápido para consultar la versión instalada, la compatibilidad (`Turing Smart Screen Python 3.10.0`) y el enlace al repositorio. El editor comprueba GitHub automáticamente al iniciarse y muestra un punto indicador y un aviso ocultable con el enlace **Ver versión** cuando hay una versión más reciente.
