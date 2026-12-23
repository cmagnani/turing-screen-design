# Proyectos, importación y exportación

[Inicio](Home) · [Primeros pasos](Guide-ES) · [English](Themes-EN) · [Français](Themes-FR) · [Deutsch](Themes-DE) · **Español**

## Guardar, renombrar y volver a abrir un proyecto

Los cambios se guardan automáticamente en un archivo editable `.turing-project`. Este contiene el perfil de pantalla, las capas, los nombres personalizados de capas y grupos, los estilos, las fuentes, los tamaños fijos, los anclajes de 9 posiciones, los grupos y el fondo incrustado. Usa **Carpeta de proyectos** en **Archivo** para encontrarlo. La ubicación predeterminada es `~/.local/share/turing-screen-design/projects`. Si se ha configurado un directorio de datos alternativo, se usa `$XDG_DATA_HOME/turing-screen-design/projects`.

Usa **Renombrar** en **Archivo** o **Inicio** para cambiar el nombre del archivo de proyecto actual (1–100 caracteres; sin separadores de ruta, caracteres de control ni punto inicial; nunca sobrescribe un proyecto existente).

Suelta el archivo en el lienzo, selecciónalo con **Abrir** o pásalo por línea de comandos (o ábrelo desde el gestor de archivos) para continuar. Si el proyecto abierto se ha modificado en otro lugar o ya no se puede escribir, el editor guarda los cambios en una copia dentro de la carpeta de proyectos. **Ctrl + Z** deshace hasta 50 cambios de la sesión actual.

## Importar o reabrir un tema existente

Selecciona `theme.yaml` o `theme.turing-project` con **Abrir**, suelta el archivo o su carpeta en el lienzo o pásalo como argumento. Conserva las imágenes referenciadas dentro de la carpeta del tema con sus rutas relativas.

- **Exportaciones de Turing Screen Design sin modificar**: cuando las sumas SHA-256 guardadas en `theme.yaml` coinciden con `background.png` y `theme.turing-project`, el editor restaura el proyecto editable exacto (fondo original, grupos, nombres personalizados y ajustes) como una copia independiente sin alterar la carpeta exportada.
- **Temas externos o modificados**: la importación crea un proyecto nuevo a partir de `theme.yaml`. Las imágenes estáticas se combinan en el fondo y los bloques de texto y medición compatibles (incluidas fuentes, tamaños fijos, anclajes de 9 posiciones, **VRAM usada** y opciones circulares/de historial) se pueden seguir editando. El resumen indica los elementos omitidos, como sensores no compatibles o imágenes que no se han encontrado.

## Exportar, instalar y previsualizar

1. Revisa **Comprobación del tema** en la cabecera para confirmar que el tema está listo para exportar.
2. Haz clic en **Exportar** en **Archivo** o **Inicio** y selecciona una carpeta local, o suelta la carpeta sobre ese botón.
3. El editor crea una subcarpeta con el nombre del proyecto (añadiendo `-2`, `-3`, … si ya existe) o `turing-design-…` si no tiene nombre. La carpeta contiene `theme.yaml`, `background.png` y una copia `theme.turing-project` verificada con sumas SHA-256 para volver a editarla sin pérdidas. Para instalar el tema, selecciona como destino la carpeta `res/themes` de Turing Smart Screen Python o copia allí la subcarpeta generada.
4. Selecciona el tema en Turing Smart Screen Python. Para verlo en el ordenador, ejecuta el siguiente comando desde la carpeta del proyecto Python y sustituye `mi-tema` por el nombre real de la subcarpeta. [Guía de temas de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mi-tema
```

## Si se bloquea la exportación

Abre **Comprobación del tema** en la cabecera para revisar todas las incidencias a la vez. Los elementos afectados se resaltan en el lienzo durante la edición, y pulsar una incidencia los selecciona y centra en la vista.

- **Elementos superpuestos**. Separa las áreas de texto o medición resaltadas. El monitor utiliza un área distinta para actualizar cada elemento.
- **Mediciones duplicadas**. La exportación admite un bloque por combinación de medición y estilo. Elige otro estilo compatible para la copia o elimínala.
- **Elementos fuera del área visible**. Mueve el elemento resaltado dentro del área visible de la pantalla (importante en pantallas redondas de 2,1″/2,8″ y en el área horizontal de 1920 × 462 px de la de 9,2″).
- **Lienzo vacío**. Añade al menos una imagen de fondo o un elemento antes de exportar.

Comprueba la resolución de destino en [Pantallas y ajustes](Screens-ES).
