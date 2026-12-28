# Proyectos, importación y exportación

[Inicio](Home) · [Primeros pasos](Guide-ES) · [Métricas y opciones](Metrics-ES) · [English](Themes-EN) · [Français](Themes-FR) · [Deutsch](Themes-DE) · **Español**

## Guardar, renombrar, plantillas y proyectos recientes

Los proyectos se guardan manualmente en un archivo editable `.turing-project` al pulsar **Guardar** (en **Archivo**, **Inicio** o la barra de acceso rápido) o **Ctrl + S**. Usa **Guardar como…** (**Ctrl + Mayús + S**) en **Archivo** para guardar una copia con otro nombre o ubicación. El archivo contiene el perfil de pantalla, el estilo y efectos de fondo, las formas vectoriales, las capas de imagen, los sensores personalizados, las capas, sus nombres, los estados oculto/bloqueado, los estilos, las fuentes, los tamaños fijos, los anclajes de 9 posiciones, las opciones avanzadas, los grupos y el fondo incrustado.

- **Carpeta de proyectos**: abre la ubicación predeterminada (`~/.local/share/turing-screen-design/projects` o `$XDG_DATA_HOME/turing-screen-design/projects`).
- **Plantillas…**: abre **Archivo → Plantillas…** para comenzar con una de las 6 plantillas listas para usar (3,5″ vertical, dos 3,5″ horizontal, 5″ horizontal, 2,1″/2,8″ redonda y 9,2″ horizontal).
- **Recientes**: abre **Archivo → Recientes** para volver a abrir hasta 8 proyectos recientes.
- **Renombrar**: cambia el nombre del archivo de proyecto actual (1–100 caracteres; sin separadores de ruta, caracteres de control ni punto inicial; nunca sobrescribe un proyecto existente).
- **Deshacer / Rehacer**: **Ctrl + Z** y **Ctrl + Mayús + Z** (o **Ctrl + Y**) gestionan hasta 50 pasos de la sesión actual.

La cabecera y el título de la ventana muestran el nombre del proyecto junto con **(Modificado)** cuando hay cambios sin guardar. Cerrar la ventana, crear un **Nuevo proyecto**, pulsar **Abrir** o soltar un `.turing-project` o un tema con cambios pendientes muestra el aviso **Cambios sin guardar** con las opciones **Guardar**, **Cerrar sin guardar** / **Continuar sin guardar** o **Cancelar**. Si el proyecto abierto cambió en otro lugar o ya no se puede escribir al guardar, se guarda una copia en la carpeta de proyectos.

## Importar o reabrir un tema existente

Selecciona `theme.yaml` o `theme.turing-project` con **Abrir**, suelta el archivo o su carpeta en el lienzo o pásalo como argumento. Conserva las imágenes referenciadas dentro de la carpeta del tema con sus rutas relativas.

- **Exportaciones de Turing Screen Design sin modificar**: cuando las sumas SHA-256 guardadas en `theme.yaml` coinciden con `background.png` y `theme.turing-project`, el editor restaura el proyecto editable exacto (fondo original, efectos, formas vectoriales, capas de imagen, sensores personalizados, grupos, nombres y opciones avanzadas) como copia independiente sin alterar la carpeta exportada. Si la exportación no incluía nombre interno, recupera el de la carpeta contenedora.
- **Temas externos o modificados**: la importación crea un proyecto nuevo a partir de `theme.yaml`, deduciendo el nombre del proyecto a partir de la carpeta contenedora (o del nombre del archivo `.yaml`). Las imágenes estáticas (`STATIC_IMAGES`) se importan y los bloques de texto, **sensores personalizados (`CUSTOM`)** y medición compatibles (fuentes, tamaños fijos, anclajes de 9 posiciones, las 42 métricas integradas y opciones circulares/de historial/barra) siguen siendo editables. El resumen indica los elementos omitidos.

Los temas importados y las exportaciones reabiertas empiezan sin marcar como modificados y solo se guardan cuando pulsas **Guardar** (**Ctrl + S**) o **Guardar como…** (**Ctrl + Mayús + S**).

## Exportar y previsualizar

1. Revisa **Comprobación del tema** en la cabecera para confirmar que el tema está listo para exportar.
2. Haz clic en **Exportar** en **Archivo** o **Inicio** y selecciona una carpeta local, o suelta la carpeta sobre ese botón.
3. El editor crea una subcarpeta con el nombre del proyecto (añadiendo `-2`, `-3`, … si ya existe) o `turing-design-…` si no tiene nombre. La carpeta contiene `theme.yaml`, `background.png` y una copia `theme.turing-project` verificada con sumas SHA-256:
   - Las **formas vectoriales** de **Dibujo** se integran en `background.png` y se omiten de `theme.yaml`, pero siguen siendo editables al reabrir `theme.turing-project`.
   - Las **capas de imagen** se exportan como `STATIC_IMAGES`, los **sensores personalizados** en `STATS / CUSTOM` y las **opciones avanzadas** directamente en `theme.yaml`.
4. Para instalar manualmente, selecciona como destino la carpeta `res/themes` de Turing Smart Screen Python o copia allí la subcarpeta generada. Para verlo en el ordenador, sustituye `mi-tema` por el nombre real de la subcarpeta. [Guía de temas de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/wiki/System-monitor-%3A-themes#open-theme-editor)

```sh
python3 theme-editor.py mi-tema
```

## Instalar y probar directamente en Turing Smart Screen Python

Usa **Archivo → Instalar y probar** para desplegar y probar el tema con un clic:

1. Configura la **Carpeta de Turing Smart Screen Python** en **Archivo → Ajustes**.
2. Pulsa **Instalar y probar** en **Archivo**.
3. El editor exporta el tema a `res/themes/<nombre>`. Las carpetas marcadas con `.turing-screen-design-managed` se actualizan de forma segura; las carpetas no gestionadas con el mismo nombre se conservan añadiendo `-2`, `-3`, ….
4. Actualiza `THEME:` en `config.yaml` y reinicia automáticamente el servicio `systemd` detectado (de sistema o de usuario) o abre `theme-editor.py`. Solo solicita privilegios de administrador con `pkexec` cuando es necesario.

## Si se bloquea la exportación

Abre **Comprobación del tema** en la cabecera para revisar todas las incidencias a la vez. Los elementos afectados se resaltan en el lienzo durante la edición, y pulsar una incidencia los selecciona y centra en la vista.

- **Elementos superpuestos**. Separa las áreas de texto o medición resaltadas. El monitor utiliza un área distinta para actualizar cada elemento.
- **Mediciones duplicadas**. La exportación admite un bloque por combinación de medición y estilo. Elige otro estilo compatible para la copia o elimínala.
- **Elementos fuera del área visible**. Mueve el elemento resaltado dentro del área visible de la pantalla (importante en pantallas redondas de 2,1″/2,8″ y en el área horizontal de 1920 × 462 px de la de 9,2″).
- **Lienzo vacío**. Añade al menos una imagen de fondo o un elemento antes de exportar.

Comprueba la resolución de destino en [Pantallas y ajustes](Screens-ES).
