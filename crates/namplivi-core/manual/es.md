# Manual de Namplivi

Namplivi es una pedalera de guitarra basada en Neural Amp Modeler. Se maneja por completo con el teclado y un lector de pantalla. El último capítulo da todos los atajos.

## Antes de empezar

Namplivi requiere Windows 11 de 64 bits, en un procesador compatible con las instrucciones AVX2, un controlador ASIO y un lector de pantalla. Windows 10 debería funcionar, pero no se ha probado. El instalador se descarga en la [página de versiones](https://github.com/thyhellcat/namplivi/releases/latest).

## El silencio de emergencia

Un acoplamiento, o un modelo mucho más fuerte que el anterior, puede sonar muy fuerte en unos auriculares o unos altavoces.

Ctrl+Mayús+Espacio silencia el sonido al instante, sin fundido, incluso cuando Namplivi no tiene el foco. El silencio se aplica a la pestaña local y a cada instancia del plugin vinculada a la aplicación.

Una nueva pulsación devuelve el sonido. Durante 1,5 segundos después de la última pulsación, una pulsación solo silencia: la repetición de la tecla no devuelve el sonido por error. F5 también devuelve el sonido.

## Primer sonido

1. Inicie Namplivi.
2. F4 abre la configuración de audio. Elija el controlador ASIO, el canal de entrada de su guitarra y el dispositivo de salida, y luego «Aplicar».
3. Ctrl+B abre el diálogo «Agregar un bloque». El tipo NAM ya está elegido. Elija «Aceptar».
4. Ctrl+M abre el Explorador de modelos NAM. Elija un modelo y luego «Cargar».
5. F5 inicia el sonido. Una nueva pulsación de F5 lo detiene.

Si no sale nada, Ctrl+I muestra el estado del audio.

## Orientarse

### La ventana

La ventana principal contiene el árbol de la cadena, el panel de ajustes del elemento seleccionado, el botón «Ayuda del teclado» y las pestañas. Tab y Mayús+Tab pasan de uno a otro. Entrar sobre un bloque lleva a sus ajustes, Esc vuelve al bloque.

Alt abre la barra de menús. La tecla Aplicaciones o Mayús+F10 abre el menú contextual del elemento seleccionado, con tres submenús: Bloque, Edición y Cadena.

Un comando que no puede actuar donde usted está aparece atenuado en los menús. Su atajo dice por qué se niega.

### El árbol de la cadena

La cadena es un árbol. Los bloques están en el primer nivel, y el sonido los recorre de arriba abajo. Las flechas recorren la cadena; Derecha e Izquierda abren y cierran una sección paralela.

Cada bloque tiene una casilla: marcada, el bloque suena; desmarcada, deja pasar el sonido sin cambiarlo. Espacio marca o desmarca. Las secciones y las vías también tienen su casilla.

### F1

F1 funciona en todas partes: en la ventana principal y en cada diálogo.

Una pulsación dice la ayuda del elemento que tiene el foco: para un bloque, su tipo y sus atajos; para un ajuste, sus límites, su unidad y las teclas que lo cambian; para un botón, lo que hace.

Dos pulsaciones rápidas abren esta ayuda en una ventana, seguida de la lista de todos los comandos, con sus atajos y si están disponibles donde usted está. Esc cierra la ventana.

### La paleta de búsqueda

Ctrl+Mayús+P abre la paleta de búsqueda. Escriba algunas palabras: encuentra los comandos cuyo nombre o ayuda las contiene. Deben encontrarse todas las palabras; las mayúsculas y los acentos no cuentan. Abajo o Tab lleva a los resultados, Entrar ejecuta el comando elegido, F1 dice su ayuda, Esc cierra la paleta.

Un primer carácter cambia lo que busca:

- `@`: un bloque de la cadena, que la paleta selecciona;
- `#`: un ajuste del bloque seleccionado, donde la paleta pone el foco;
- `?`: la ayuda de un comando, sin ejecutarlo;
- `>`, o nada: los comandos.

### Los anuncios y el Registro

En el nivel Mínimo, el inicial, Namplivi anuncia los fallos, los incidentes de audio y el silencio de emergencia. El nivel Normal anuncia también el modelo o la respuesta al impulso elegidos, la apertura y el guardado de una cadena, el deshacer y el rehacer, el inicio y la parada del audio. El submenú Opciones, Nivel de anuncios elige el nivel.

Ctrl+J abre el Registro: la lista de los 500 últimos eventos desde el inicio de Namplivi. Entrar abre el texto de un evento. Esc vuelve a donde usted estaba.

## Construir una cadena

### Agregar un bloque

Ctrl+B abre el diálogo «Agregar un bloque». Elija el tipo y luego el nombre, que sigue al tipo mientras usted no lo cambie. El bloque llega después del elemento seleccionado, al final de la vía seleccionada, o al final de la cadena si no hay nada seleccionado.

Cada efecto tiene también su atajo directo, que abre el mismo diálogo con el tipo ya elegido: Ctrl+Mayús+O para un boost, Ctrl+Mayús+D para un delay, Ctrl+Mayús+R para una reverberación, Ctrl+Mayús+C para un compresor, Ctrl+Mayús+G para una puerta de ruido. «Agregar una convolución…», en el menú Cadena, abre directamente el Explorador de respuestas al impulso.

### Cambiar el nombre y mover

F2 cambia el nombre del elemento seleccionado. Dos elementos vecinos no pueden tener el mismo nombre. Cuando un nombre ya está en uso, agregar, pegar y duplicar añaden «(2)», «(3)».

Alt+Arriba y Alt+Abajo mueven el elemento antes o después de su vecino.

### Eliminar, copiar, pegar

Supr elimina el elemento seleccionado, sin preguntar: Ctrl+Z lo devuelve. El foco va al elemento siguiente, si no al anterior, si no al padre.

Ctrl+X corta, Ctrl+C copia, Ctrl+V pega, Ctrl+D duplica. Este portapapeles es el de la cadena, no el de Windows.

Una vía no se mueve, ni se elimina, ni se copia sola. Una sección solo se pega en el primer nivel.

### Deshacer y rehacer

Ctrl+Z deshace, Ctrl+Y rehace. Cada modificación de la cadena y cada cambio de ajuste es un paso. Una tecla mantenida hace un solo paso. Cada pestaña tiene su propio historial.

## Los modelos NAM

Un modelo NAM es un archivo `.nam` que reproduce el sonido de un amplificador o de un pedal reales.

### Elegir un modelo

Ctrl+M, sobre un bloque NAM, abre el Explorador de modelos NAM. Muestra los modelos de la carpeta y de sus subcarpetas. Se abre en la última carpeta leída, si no en la carpeta de modelos.

El explorador contiene, en orden:

- la carpeta, que puede escribir y confirmar con Entrar, y los botones «Elegir una carpeta…» y «Actualizar»;
- la búsqueda, que busca todas las palabras escritas en los nombres de los archivos y de las carpetas y en los detalles de los modelos, sin tener en cuenta las mayúsculas ni los acentos;
- la lista de modelos;
- los detalles del modelo seleccionado: su nombre, su autor, su arquitectura, la frecuencia esperada, los niveles que declara. Lo que el archivo no dice es «Desconocido»;
- el tamaño que se cargará, solo para un modelo que ofrece varios; el más potente está elegido de antemano;
- las casillas «Preescucha» y «Escuchar solo»;
- los botones «Abrir un archivo…», «Cargar» y «Cancelar».

Ctrl+L va a la carpeta, Ctrl+F a la búsqueda, Ctrl+R vuelve a leer la carpeta. Abajo, desde la búsqueda, lleva a la lista. Las flechas recorren los modelos sin cargarlos. Entrar o «Cargar» carga el modelo seleccionado, Esc cierra el explorador sin cambiar nada.

Ctrl+M sobre un bloque Boost lo convierte en un bloque NAM, que conserva su ganancia.

### La preescucha

«Preescucha» está marcada al principio: el modelo seleccionado en la lista suena al instante en lugar del del bloque. «Escuchar solo» hace sonar el bloque sin el resto de la cadena. Namplivi recuerda estas dos opciones. Una preescucha no entra ni en el deshacer ni en la cadena guardada.

### La frecuencia de un modelo

La cadena funciona a 48 kHz. Un modelo que declara otra frecuencia se rechaza.

Un modelo que no declara su frecuencia pide su permiso antes de cargarse a 48 kHz. Namplivi recuerda su permiso para ese archivo. En el explorador, la preescucha lo reproduce sin preguntar; es la carga la que pregunta.

### Sin normalizar o Normalizado

El ajuste «Modo de salida NAM» de un bloque NAM tiene dos valores. Sin normalizar reproduce el modelo al nivel en que se grabó. Normalizado lleva su volumen percibido a un nivel común, para comparar los modelos.

Cuando usted carga un modelo, el bloque pasa a Normalizado si el modelo lo permite, salvo si eligió Sin normalizar a mano en ese bloque. Normalizado no está disponible cuando el bloque no tiene modelo, cuando el modelo no declara su volumen percibido, o cuando la corrección superaría 60 dB.

### Un pedal antes del amplificador

Si coloca un modelo de pedal antes de un modelo de amplificador, pase el bloque del pedal a Sin normalizar. En Normalizado, su nivel de salida cambia, y el amplificador ya no recibe la señal como la daría el pedal real.

## Las respuestas al impulso

Una respuesta al impulso es un archivo WAV que da al sonido el color de una pantalla o de una sala.

Ctrl+R, sobre un bloque NAM, abre el Explorador de respuestas al impulso. Se recorre como el de modelos. La respuesta elegida suena después del modelo del bloque: suele ser una pantalla. «Escuchar solo» hace oír la respuesta detrás del modelo del bloque, sin el resto de la cadena; está atenuado cuando no hay ningún modelo cargado antes de la respuesta.

Ctrl+R de nuevo sobre el mismo bloque reemplaza su respuesta; Ctrl+Z devuelve la anterior. Ctrl+Mayús+I quita la respuesta de un bloque NAM.

Un bloque Convolución solo reproduce una respuesta al impulso, por ejemplo una sala o una reverberación. «Agregar una convolución…», en el menú Cadena, abre el explorador y luego agrega el bloque con el nombre del archivo. Ctrl+R reemplaza su respuesta; siempre conserva una. Su Mezcla parte del 100 % para una pantalla y del 25 % para una sala: Namplivi reconoce una pantalla porque casi toda su energía llega en los primeros 100 milisegundos.

Namplivi acepta archivos WAV PCM de 16, 24 o 32 bits o de coma flotante de 32 bits, mono o estéreo, de 8 a 192 kHz, de 32 MiB como máximo y de 20 segundos como máximo una vez quitado el silencio del final.

## Los ajustes de los bloques

### Cambiar un ajuste

El panel de ajustes muestra un campo para cada número, una casilla para cada interruptor y una lista para cada opción.

En un campo, Arriba y Abajo cambian el valor un paso pequeño, Re Pág y Av Pág un paso grande. También puede escribir un valor, con la unidad opcional, y luego Entrar. Espacio marca una casilla. Alt+Abajo abre una lista. Esc vuelve al bloque.

Un ajuste que no actúa en el modo elegido aparece atenuado y conserva su valor.

### Los ajustes compactos

Los ajustes compactos muestran los ajustes del bloque en una sola fila, en lugar del panel. Ctrl+E, o la casilla «Ajustes compactos» del menú Opciones, pasa de una vista a otra en toda la aplicación.

Tab, desde la cadena, lleva a la fila. Izquierda y Derecha eligen el ajuste. Arriba y Abajo cambian el valor un paso pequeño, Re Pág y Av Pág un paso grande, Inicio y Fin lo llevan a sus límites. Sobre un número, Entrar abre un campo para escribir el valor. Esc vuelve al bloque.

### El bloque NAM

- Ganancia de entrada: la fuerza con la que la señal ataca el modelo; más ganancia da más saturación.
- Volumen de salida: el nivel del bloque después del modelo y de su respuesta al impulso, para igualarlo con los demás bloques.
- Graves, Medios, Agudos: el ecualizador del bloque, siempre activo y sin casilla. En 5, dejan el sonido tal cual.
- Modo de salida NAM: Sin normalizar o Normalizado.

### Boost

- Tipo: Limpio solo sube el nivel; Agudos corta los graves y Medios realza los medios, ambos saturando suavemente.
- Ganancia de entrada: cuánto sube el nivel el boost, para empujar lo que le sigue.

### Delay

- Modo: Normal deja el sonido donde está; Ping-pong envía los ecos de un lado al otro; Desfase retrasa un lado un poco más que el otro.
- Tiempo: el tiempo entre una nota y su eco.
- Realimentación: la parte de cada eco que vuelve como un nuevo eco; cuanto mayor es, más duran las repeticiones.
- Mezcla: el equilibrio entre el sonido original y los ecos.
- Anchura, en Ping-pong y en Desfase: la separación de los ecos entre los dos lados.
- Primer eco a la derecha, en Ping-pong: los ecos salen de la derecha.
- Separación, en Desfase: cuánto después llega el eco de un lado respecto al del otro; un poco ensancha el eco, más lo desdobla.
- Derecha adelantada, en Desfase: el eco de la derecha llega primero.
- Preajuste: ajusta a la vez el modo, el tiempo, la realimentación y el ecualizador para un sonido conocido, como Slapback o Eco de cinta; cambiar uno de ellos lo vuelve Personalizado.
- Sincronizar al tempo: el tiempo se vuelve un valor de nota, elegido en Valor de nota. En un programa de música, el plugin sigue su tempo; en otro caso, el delay sigue su propio Tempo.
- Corte de graves y corte de agudos de las repeticiones: quitan los graves y los agudos de los ecos, un poco más en cada repetición, como una cinta o un delay analógico.
- Estante grave, banda media y estante agudo: suben o bajan los graves, los medios y los agudos de los ecos, cada uno con su frecuencia; la banda media tiene también su anchura (Q). A 0 dB una banda está apagada.
- Un modelo NAM en un delay: Ctrl+M, el mismo atajo que para un bloque NAM, pone un modelo en el bucle del delay. El primer eco y cada repetición lo atraviesan, como una máquina de cinta o un circuito analógico; el sonido original nunca, y un delay omitido no suena ningún modelo. «Quitar el modelo de bucle del delay», en el menú Bloque, lo quita.
- Empuje y nivel del modelo de bucle: cuánto empujan los ecos el modelo, y luego su nivel tras él. El modelo devuelve los ecos al nivel de lo que entra, seguido mientras suena: nunca suenan más fuerte que su guitarra.
- Sus propios preajustes de delay: «Guardar el delay como preajuste…», en el menú Bloque, guarda los ajustes del delay, su sincronización al tempo y su modelo de bucle con un nombre; «Cargar un preajuste de delay…» aplica uno al delay seleccionado, en un solo paso de deshacer.

Sus preajustes son archivos en Documentos/Namplivi/Delay presets: bórrelos o compártalos desde allí. El modelo de un preajuste solo se vuelve a poner si su archivo se encuentra sin cambios; si no, el delay se carga sin él y lo dice. Con un modelo de bucle, el tiempo más corto es un bloque de audio.

### Reverberación

- Tipo: Digital, Sala, Placa o Muelle.
- Decaimiento: la duración de la reverberación.
- Amortiguación de agudos: cuanto más fuerte es, más oscura suena la reverberación.
- Mezcla: el equilibrio entre el sonido original y la reverberación.
- Anchura: la extensión de la reverberación a la izquierda y a la derecha; el sonido original no se mueve.

### Compresor

El Tipo elige entre un compresor Pedal, con pocos ajustes sencillos, y un compresor Estudio. Cada tipo conserva sus valores cuando usted pasa al otro.

En Pedal:

- Sustain: cuánto iguala el compresor el nivel y sostiene las notas.
- Ataque: Rápido atrapa el inicio de cada nota; Lento deja pasar el ataque de la púa.
- Mezcla: el equilibrio entre el sonido original y el sonido comprimido.
- Nivel: el nivel de salida, para compensar lo que la compresión quita.

En Estudio:

- Preajuste: Suave, Sustain, Squash o Limitador ajustan de una vez el umbral, la ratio, el ataque, la liberación y la ganancia de salida. Cambiar uno a mano pasa a Personalizado.
- Umbral: el nivel por encima del cual el compresor baja el sonido.
- Ratio: la fuerza de la reducción; en 4, 4 dB por encima del umbral salen como 1 dB.
- Ataque: la rapidez con la que reacciona el compresor.
- Liberación: la rapidez con la que suelta.
- Ganancia de salida: el nivel después de la compresión.
- Mezcla: el equilibrio entre el sonido original y el sonido comprimido.

### Puerta de ruido

- Umbral: el nivel que la señal debe alcanzar para que la puerta se abra; por debajo, se cierra y silencia el ruido.
- Liberación: la rapidez con la que se cierra la puerta.
- Mantenimiento: cuánto tiempo la puerta sigue abierta, para no cortar el final de las notas.
- Rango: cuánto baja el sonido la puerta cuando está cerrada.

### Convolución

- Nivel: el nivel de la respuesta al impulso sola.
- Mezcla: el equilibrio entre el sonido original y la respuesta.

## Tocar en paralelo

Una sección paralela reparte el sonido entre varias vías, que suenan al mismo tiempo. Sus vías están en el segundo nivel del árbol, y sus bloques en el tercero.

Ctrl+Mayús+B abre el diálogo «Agregar un bloque en paralelo». Sobre un bloque del primer nivel, crea una sección «Paralelo» de dos vías: el bloque original en la primera, el nuevo en la segunda. Sobre una vía o un bloque de una vía, agrega una vía después de esta; sobre una sección, una última vía. Una sección tiene ocho vías como máximo, y una vía no contiene ninguna sección.

Alt+Izquierda y Alt+Derecha pasan un bloque al final de la vía anterior o siguiente. Una vía vaciada desaparece. Una sección reducida a una vía devuelve sus bloques a la cadena, si ni la sección ni esa vía están omitidas o ajustadas. Todo esto se deshace en un paso.

Los ajustes de una vía:

- Volumen de la vía: su nivel en la mezcla de la sección.
- Panorama: en el centro, los dos lados suenan a pleno volumen; hacia un lado, el otro baja, hasta el silencio al 100 %. Desde la cadena, Ctrl+Mayús+Izquierda y Ctrl+Mayús+Derecha lo desplazan, Ctrl+Mayús+Inicio lo devuelve al centro.
- Invertir la polaridad: invierte la forma de onda de la vía.
- Silenciar esta vía: la hace callar sin quitarla.
- Escuchar solo esta vía: hace callar las demás vías de la sección.
- Retardo de la vía: desplaza su sonido respecto a las demás vías.

El ajuste de la sección, «Compensar las diferencias de latencia», marcado al principio, retrasa las vías más rápidas para que todas sigan a tiempo.

## Guardar y abrir una cadena

Ctrl+S guarda la cadena; la primera vez, Namplivi pregunta dónde. Ctrl+Mayús+S la guarda en otro archivo. Ctrl+O abre una cadena guardada. Ctrl+N vacía la cadena. Los archivos de cadena llevan la extensión `.namplivi` y van por defecto a `Documents\Namplivi\Projects`.

El archivo guarda la cadena, sus nombres y sus ajustes, y la ubicación de los modelos y de las respuestas al impulso, relativa a la carpeta del archivo cuando están en el mismo disco. No contiene esos archivos: mueva la cadena y sus archivos juntos; si no, ya no los encuentra. Tampoco guarda la configuración de audio, que pertenece al equipo. En cada guardado, la versión anterior pasa a ser un archivo `.bak`.

Un archivo dañado se rechaza, y la cadena abierta no cambia.

Antes de Ctrl+N, Ctrl+O o del cierre de Namplivi, si la cadena tiene cambios sin guardar, Namplivi pregunta si hay que guardarlos. En la pestaña de una pista, Ctrl+N y Ctrl+O no preguntan nada: Ctrl+Z deshace. Durante una actualización, Namplivi no pregunta nada: aparta los cambios y los devuelve en el siguiente inicio.

## TONE3000

TONE3000 es un sitio gratuito de modelos y de respuestas al impulso. Pide una cuenta, gratuita también. Ctrl+T abre la ventana TONE3000 de Namplivi.

### Iniciar sesión

«Iniciar sesión en TONE3000» abre su navegador; una vez iniciada la sesión, le devuelve a Namplivi. Si esto no funciona, «Iniciar sesión con un código» muestra un código que hay que escribir en la página de inicio de sesión de TONE3000: «Copiar el código» lo copia, «Abrir la página de inicio de sesión» lo copia y abre la página. Namplivi guarda la sesión en el Administrador de credenciales de Windows. TONE3000, Cerrar sesión en TONE3000 la olvida.

### Buscar

- Lista: Búsqueda, Favoritos, Tendencias, Novedades o Mis descargas en TONE3000.
- Tipo: Modelos NAM, Respuestas al impulso o Todo.
- Equipo: casillas para Amplificador y pantalla, Cabezal, Pantalla, Pedal, Equipo de estudio, Espacio acústico, Experimental. Espacio marca, Entrar vuelve a cargar la lista. Ninguna casilla marcada equivale a todas.
- Arquitectura: A2, A1 o Personalizada.
- Filtrar, en Búsqueda, Favoritos y Mis descargas en TONE3000: unas palabras, y luego Entrar.
- Ordenar por, solo en Búsqueda: Relevancia, Tendencia, Más recientes o Más descargados.

La lista «Sonidos» da los resultados, y la «Ficha del sonido» los detalles del sonido seleccionado: creador, licencia, número de modelos, descripción. Ctrl+D agrega el sonido a sus favoritos o lo quita de ellos.

### Descargar

Entrar abre un sonido. Marque con Espacio los modelos que quiera y luego elija el botón de descarga, que dice lo que va a tomar. Un modelo ya descargado lleva la mención «ya descargado». Esc cancela una descarga en curso, luego vuelve atrás, luego cierra la ventana.

Los modelos van a su carpeta de modelos, las respuestas al impulso a su carpeta de respuestas al impulso, cada sonido en su propia carpeta llamada «Creador - Título».

## El plugin en un programa de música

El instalador pone el plugin VST3 en la carpeta VST3 de Windows. Agregue el efecto Namplivi en una pista de su programa de música.

La ventana del plugin tiene un botón «Editar en Namplivi». Inicia la aplicación si no está abierta, y le abre una pestaña para esa pista. La pestaña lleva el nombre de la pista, seguido del nombre del programa de música si este lo da; si el programa no nombra la pista, se llama «Instancia 1», «Instancia 2». En esta pestaña, usted construye la cadena como en la pestaña local.

Ctrl+Tab y Ctrl+Mayús+Tab pasan de una pestaña a otra, Ctrl+1 a Ctrl+9 van a una pestaña por su posición. Ctrl+F4 cierra la pestaña de una pista; la pestaña local no se cierra.

La pestaña de una pista tiene un ajuste «Modo de entrada»: Promedio de ambos canales, Solo izquierdo, Solo derecho o Mono dual.

El programa de música inicia el audio y gestiona los dispositivos: F4 y F5 no sirven en esta pestaña. Puede automatizar dos ajustes del plugin, Ganancia de entrada y Volumen de salida. La cadena se guarda con el proyecto del programa de música; en esta pestaña, Ctrl+S guarda una copia en un archivo.

Una instancia que no está vinculada a ninguna aplicación no tiene silencio de emergencia: use entonces los comandos de su programa de música.

La aplicación y el plugin deben ser de la misma versión. El instalador instala los dos juntos.

## Los ajustes de la aplicación

### Audio

F4 abre la configuración de audio:

- Controlador ASIO, y el botón «Panel del controlador…» que abre los ajustes del controlador;
- Frecuencia de muestreo en hercios; la cadena funciona siempre a 48 kHz y Namplivi convierte las demás frecuencias;
- Período solicitado en muestras;
- Canal de entrada;
- Dispositivo de salida: las salidas del controlador ASIO, o un dispositivo de Windows, que añade latencia;
- Canal de salida izquierdo y Canal de salida derecho;
- los botones «Actualizar dispositivos», «Aplicar» y «Cancelar».

Namplivi conserva esta configuración para los próximos inicios. Si el controlador desaparece, por ejemplo cuando se desconecta la interfaz, Namplivi lo vuelve a abrir por sí mismo cuando regresa.

Ctrl+I abre la ventana «Estado del audio y del modelo»: el controlador, la frecuencia y el período efectivos, la latencia total, los niveles de pico, la carga, los errores y el modelo del bloque seleccionado. Esc la cierra.

Ctrl+L abre el Medidor numérico NAM del bloque NAM seleccionado. «Medir dos segundos» mide los niveles en la entrada de Namplivi, en la entrada del modelo y en la salida del bloque. El audio debe estar iniciado.

### Idioma

Namplivi habla alemán, español, francés, inglés, italiano, japonés y portugués de Brasil. Toma el idioma de Windows, o el inglés si Windows habla otro. El submenú Opciones, Idioma lo cambia al instante, y Namplivi recuerda su elección.

### Carpetas

Opciones, Carpetas… elige la carpeta de modelos y la carpeta de respuestas al impulso. Por defecto, son `Documents\Namplivi\Models` y `Documents\Namplivi\Impulse responses`. Cambiar de carpeta no mueve ningún archivo.

### Actualizaciones

Al iniciarse, Namplivi busca una versión más reciente y se la propone si encuentra una. Ayuda, Buscar actualizaciones… hace la misma búsqueda en cualquier momento. Si usted acepta, Namplivi descarga la versión, verifica su firma, se cierra, la instala y se reinicia.

### Informar de un problema

Informe de un problema en las [Issues](https://github.com/thyhellcat/namplivi/issues) de Namplivi. Adjunte el archivo `namplivi.log`: Ayuda, Abrir la carpeta del registro abre su carpeta, con el archivo seleccionado. Antes de reproducir el problema, marque Ayuda, Registro detallado: el archivo dirá más.

## Namplivi en Mac

Namplivi también funciona en macOS 11 o posterior, en un Mac con procesador Apple Silicon. Los Mac con procesador Intel no son compatibles. El sonido pasa por Core Audio y la voz por VoiceOver.

En el resto de este manual, las teclas son las de Windows. En Mac, Comando sustituye a Ctrl y Opción sustituye a Alt; cuando Comando tomaría un atajo de macOS, Namplivi usa la tecla Control. El capítulo siguiente da las teclas del Mac.

### La configuración de audio en Mac

«Ajustes…», en el menú Namplivi, abre la configuración de audio, igual que <!-- settings-chord-mac --> y F4:

- Dispositivo de entrada: por el que entra la guitarra, por ejemplo su interfaz de audio. La lista solo muestra los dispositivos que graban;
- Dispositivo de salida: al que va el sonido. Elegir la entrada pone aquí el mismo dispositivo cuando reproduce; después puede elegir otro;
- Frecuencia de muestreo en hercios y Período solicitado en muestras, como en Windows;
- Canal de entrada, entre los canales del dispositivo de entrada;
- Canal de salida izquierdo y Canal de salida derecho, entre los canales del dispositivo de salida;
- los botones «Actualizar dispositivos», «Aplicar» y «Cancelar».

Un dispositivo de salida distinto del de entrada añade latencia; Namplivi mantiene los dos sincronizados. Una sola interfaz para la entrada y la salida da la latencia más corta.

La primera vez que Namplivi abre un dispositivo de entrada, macOS pide acceso al micrófono. Permítalo: sin este acceso, el sonido de la guitarra no entra.

### Las teclas de función

Namplivi usa las teclas de función: F1 para la ayuda, F2 para cambiar el nombre, F4 para la configuración de audio, F5 para iniciar el sonido. En la mayoría de los teclados de Mac, estas teclas ajustan primero el brillo, el volumen o la reproducción. Mantenga pulsada la tecla Fn, o globo, al pulsar F1 para obtener F1.

Para no tener que mantener Fn, abra Ajustes del Sistema, Teclado, Atajos de teclado…, Teclas de función, y active «Usar teclas de función (F1, F2, etc.) como teclas de función estándar». Fn da entonces el brillo y el volumen.

## Los atajos en Mac

Las teclas del Mac, menú por menú:

<!-- shortcuts-mac -->

## Los atajos

<!-- shortcuts -->
