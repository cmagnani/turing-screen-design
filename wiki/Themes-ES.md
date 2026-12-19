# Proyectos, importación y exportación

[Inicio](Home) · [Primeros pasos](Guide-ES) · [English](Themes-EN) · [Français](Themes-FR) · [Deutsch](Themes-DE) · **Español**

## Guardar y volver a abrir un proyecto

Los cambios se guardan automáticamente en un archivo editable `.turing-project`. Este contiene el perfil de pantalla, las capas, los estilos, los grupos y el fondo incrustado. Usa **Carpeta de proyectos** para encontrarlo. La ubicación predeterminada es `~/.local/share/turing-screen-design/projects`. Si se ha configurado un directorio de datos alternativo, se usa `$XDG_DATA_HOME/turing-screen-design/projects`.

Suelta el archivo en el lienzo o selecciónalo con **Abrir** para continuar. Si el proyecto abierto se ha modificado en otro lugar o ya no se puede escribir, el editor guarda los cambios en una copia dentro de la carpeta de proyectos. **Ctrl + Z** deshace hasta 50 cambios de la sesión actual.

## Importar un tema existente

Selecciona el archivo `theme.yaml` con **Abrir** o suelta el archivo o su carpeta en el lienzo. Conserva las imágenes referenciadas dentro de la carpeta del tema con sus rutas relativas.

La importación crea un proyecto nuevo. Las imágenes estáticas se combinan en el fondo. Los bloques de texto y medición compatibles se pueden seguir editando. El resumen indica los elementos omitidos, como sensores no compatibles o imágenes que no se han encontrado.

## Exportar, instalar y previsualizar

1. Haz clic en **Exportar** y selecciona una carpeta local, o suelta la carpeta sobre ese botón.
2. El editor crea una subcarpeta `turing-design-…` con `theme.yaml` y `background.png`. Para instalar el tema, selecciona como destino la carpeta `res/themes` de Turing Smart Screen Python o copia allí la subcarpeta generada.
3. Selecciona el tema en Turing Smart Screen Python. Para verlo en el ordenador, ejecuta el siguiente comando desde la carpeta del proyecto Python y sustituye `turing-design-ABCD12` por el nombre real de la subcarpeta. [Guía de temas de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py turing-design-ABCD12
```

## Si se bloquea la exportación

- **Elementos superpuestos**. Separa las áreas de texto o medición resaltadas. El monitor utiliza un área distinta para actualizar cada elemento.
- **Mediciones duplicadas**. La exportación admite un bloque por combinación de medición y estilo. Elige otro estilo compatible para la copia o elimínala.
- **Lienzo vacío**. Añade al menos una imagen de fondo o un elemento antes de exportar.

Comprueba la resolución de destino en [Pantallas y ajustes](Screens-ES).
