# Turing Screen Design

[English](README.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · **Español**

Turing Screen Design es un editor independiente para Linux que permite crear temas para [Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python). Está desarrollado en Rust con GTK4 y permite componer el tema arrastrando fondos, etiquetas y datos del sistema sobre el lienzo.

## Funciones

- Los 11 tamaños de pantalla compatibles con Turing Smart Screen Python 3.10.0, en vertical y horizontal, con vista previa circular para pantallas redondas.
- Mediciones de CPU, GPU, memoria, disco y red. Según la medición, se pueden mostrar como valores, barras, indicadores circulares o gráficos históricos. La vista previa muestra datos simulados.
- Posición y tamaño precisos, alineación, distribución con espaciado uniforme, agrupación y opción para deshacer cambios.
- Guardado automático en archivos `.turing-project` que se pueden volver a abrir arrastrándolos al lienzo.

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Desde la raíz del repositorio, ejecuta el siguiente comando.

```sh
cargo run --locked
```

## Crear y exportar un tema

1. Elige el tamaño y la orientación de la pantalla. Arrastra un fondo PNG o JPEG y bloques de medición al lienzo.
2. Coloca los elementos. Usa **Ctrl + rueda del ratón** para hacer zoom, **Espacio + arrastrar** para desplazar la vista y **Ajustar** para ver el tema completo.
3. Haz clic en **Exportar** o suelta una carpeta de destino sobre ese botón. El editor crea dentro una carpeta `turing-design-…` con `theme.yaml` y `background.png`. Para instalar el tema, selecciona como destino la carpeta `res/themes` de Turing Smart Screen Python.

Para partir de un tema existente, abre su archivo `theme.yaml` o arrastra su carpeta al lienzo. El editor indica si se han omitido elementos durante la importación.

## Ajustes

El botón con forma de engranaje abre los **Ajustes**. Ahí puedes elegir el idioma, el tema de color y los valores predeterminados de tamaño y orientación para los proyectos nuevos. La interfaz sigue el idioma del sistema y está disponible en español, inglés, francés y alemán. En otros idiomas, se muestra en inglés. Si eliges el idioma manualmente, el cambio se aplica al reiniciar el editor.
