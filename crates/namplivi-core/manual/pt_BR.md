# Manual do Namplivi

O Namplivi é uma pedaleira de guitarra construída sobre o Neural Amp Modeler. Você o controla inteiramente pelo teclado, com um leitor de tela. O último capítulo traz todos os atalhos.

## Antes de começar

O Namplivi requer o Windows 11 de 64 bits, em um processador compatível com as instruções AVX2, um driver ASIO e um leitor de tela. O Windows 10 deve funcionar, mas não foi testado. O instalador pode ser baixado na [página de versões](https://github.com/thyhellcat/namplivi/releases/latest).

## O silenciamento de emergência

Uma microfonia, ou um modelo muito mais alto que o anterior, pode sair muito alto em um fone de ouvido ou em caixas de som.

Ctrl+Shift+Espaço silencia o som na hora, sem fade, mesmo quando o Namplivi não está com o foco. O silenciamento vale para a aba local e para cada instância do plugin vinculada ao aplicativo.

Pressionar de novo devolve o som. Durante 1,5 segundo após o último pressionamento, pressionar apenas silencia: a repetição da tecla não devolve o som por engano. F5 também devolve o som.

## Primeiro som

1. Inicie o Namplivi.
2. F4 abre a configuração de áudio. Escolha o driver ASIO, o canal de entrada da sua guitarra e o dispositivo de saída, depois “Aplicar”.
3. Ctrl+B abre a caixa de diálogo “Adicionar um bloco”. O tipo NAM já está escolhido. Escolha “OK”.
4. Ctrl+M abre o navegador de modelos NAM. Escolha um modelo, depois “Carregar”.
5. F5 inicia o som. Pressionar F5 de novo o interrompe.

Se nada sair, Ctrl+I mostra o estado do áudio.

## Orientar-se

### A janela

A janela principal contém a árvore da cadeia, o painel de ajustes do elemento selecionado, o botão “Ajuda do teclado” e as abas. Tab e Shift+Tab passam de um para o outro. Enter em um bloco leva aos seus ajustes, Esc volta ao bloco.

Alt abre a barra de menus. A tecla Aplicativos ou Shift+F10 abre o menu de contexto do elemento selecionado, com três submenus: Bloco, Editar e Cadeia.

Um comando que não pode agir onde você está aparece esmaecido nos menus. Seu atalho diz por que ele recusa.

### A árvore da cadeia

A cadeia é uma árvore. Os blocos ficam no primeiro nível, e o som passa por eles de cima para baixo. As setas percorrem a cadeia; Seta para a direita e Seta para a esquerda abrem e fecham uma seção paralela.

Cada bloco tem uma caixa de seleção: marcada, o bloco toca; desmarcada, ele deixa o som passar sem alterá-lo. Espaço marca ou desmarca. As seções e as vias também têm sua caixa.

### F1

F1 funciona em todo lugar: na janela principal e em cada caixa de diálogo.

Pressionar uma vez diz a ajuda do elemento que está com o foco: para um bloco, seu tipo e seus atalhos; para um ajuste, seus limites, sua unidade e as teclas que o alteram; para um botão, o que ele faz.

Pressionar duas vezes rapidamente abre essa ajuda em uma janela, seguida da lista de todos os comandos, com seus atalhos e se estão disponíveis onde você está. Esc fecha a janela.

### A paleta de pesquisa

Ctrl+Shift+P abre a paleta de pesquisa. Digite algumas palavras: ela encontra os comandos cujo nome ou ajuda as contém. Todas as palavras precisam ser encontradas; maiúsculas e acentos não contam. Seta para baixo ou Tab leva aos resultados, Enter executa o comando escolhido, F1 diz sua ajuda, Esc fecha a paleta.

Um primeiro caractere muda o que ela procura:

- `@`: um bloco da cadeia, que a paleta seleciona;
- `#`: um ajuste do bloco selecionado, onde a paleta coloca o foco;
- `?`: a ajuda de um comando, sem executá-lo;
- `>`, ou nada: os comandos.

### Os anúncios e o Diário

No nível Mínimo, o inicial, o Namplivi anuncia as falhas, os incidentes de áudio e o silenciamento de emergência. O nível Normal anuncia também o modelo ou a resposta ao impulso escolhidos, a abertura e o salvamento de uma cadeia, o desfazer e o refazer, o início e a parada do áudio. O submenu Opções, Nível de anúncios escolhe o nível.

Ctrl+J abre o Diário: a lista dos últimos 500 eventos desde que o Namplivi foi iniciado. Enter abre o texto de um evento. Esc volta para onde você estava.

## Montar uma cadeia

### Adicionar um bloco

Ctrl+B abre a caixa de diálogo “Adicionar um bloco”. Escolha o tipo, depois o nome, que acompanha o tipo enquanto você não o alterar. O bloco entra após o elemento selecionado, no fim da via selecionada, ou no fim da cadeia se nada estiver selecionado.

Cada efeito também tem seu atalho direto, que abre a mesma caixa de diálogo com o tipo já escolhido: Ctrl+Shift+O para um boost, Ctrl+Shift+D para um delay, Ctrl+Shift+R para um reverb, Ctrl+Shift+C para um compressor, Ctrl+Shift+G para um noise gate. “Adicionar uma convolução…”, no menu Cadeia, abre diretamente o navegador de respostas ao impulso.

### Renomear e mover

F2 renomeia o elemento selecionado. Dois elementos vizinhos não podem ter o mesmo nome. Quando um nome já está em uso, adicionar, colar e duplicar acrescentam “(2)”, “(3)”.

Alt+Seta para cima e Alt+Seta para baixo movem o elemento para antes ou depois do seu vizinho.

### Excluir, copiar, colar

Del exclui o elemento selecionado, sem perguntar: Ctrl+Z o devolve. O foco vai para o elemento seguinte, senão para o anterior, senão para o pai.

Ctrl+X recorta, Ctrl+C copia, Ctrl+V cola, Ctrl+D duplica. Esta área de transferência é a da cadeia, não a do Windows.

Uma via não pode ser movida, excluída nem copiada sozinha. Uma seção só pode ser colada no primeiro nível.

### Desfazer e refazer

Ctrl+Z desfaz, Ctrl+Y refaz. Cada modificação da cadeia e cada alteração de ajuste é uma etapa. Uma tecla mantida pressionada faz uma única etapa. Cada aba tem seu próprio histórico.

## Os modelos NAM

Um modelo NAM é um arquivo `.nam` que reproduz o som de um amplificador ou de um pedal reais.

### Escolher um modelo

Ctrl+M, em um bloco NAM, abre o navegador de modelos NAM. Ele mostra os modelos da pasta e de suas subpastas. Ele abre na última pasta lida, senão na pasta dos modelos.

O navegador contém, nesta ordem:

- a pasta, que você pode digitar e confirmar com Enter, e os botões “Escolher uma pasta…” e “Atualizar”;
- a pesquisa, que procura todas as palavras digitadas nos nomes dos arquivos e das pastas e nos detalhes dos modelos, sem considerar maiúsculas nem acentos;
- a lista dos modelos;
- os detalhes do modelo selecionado: seu nome, seu autor, sua arquitetura, a taxa de amostragem esperada, os níveis que ele declara. O que o arquivo não diz aparece como “Desconhecido”;
- o tamanho a carregar, apenas para um modelo que oferece vários; o mais potente vem escolhido;
- as caixas “Pré-escuta” e “Ouvir sozinho”;
- os botões “Abrir um arquivo…”, “Carregar” e “Cancelar”.

Ctrl+L vai para a pasta, Ctrl+F para a pesquisa, Ctrl+R lê a pasta de novo. Seta para baixo, a partir da pesquisa, leva à lista. As setas percorrem os modelos sem carregá-los. Enter ou “Carregar” carrega o modelo selecionado, Esc fecha o navegador sem mudar nada.

Ctrl+M em um bloco Boost o transforma em um bloco NAM, que mantém seu ganho.

### A pré-escuta

“Pré-escuta” vem marcada: o modelo selecionado na lista toca na hora, no lugar do modelo do bloco. “Ouvir sozinho” faz o bloco tocar sem o resto da cadeia. O Namplivi lembra essas duas escolhas. Uma pré-escuta não entra no desfazer nem na cadeia salva.

### A taxa de amostragem de um modelo

A cadeia funciona a 48 kHz. Um modelo que declara outra taxa de amostragem é recusado.

Um modelo que não declara sua taxa de amostragem pede sua concordância antes de ser carregado a 48 kHz. O Namplivi lembra sua concordância para esse arquivo. No navegador, a pré-escuta o toca sem perguntar; é o carregamento que pergunta.

### Bruto ou Normalizado

O ajuste “Modo de saída do NAM” de um bloco NAM tem dois valores. Bruto toca o modelo no nível em que foi gravado. Normalizado leva seu volume percebido a um nível comum, para comparar os modelos.

Quando você carrega um modelo, o bloco passa para Normalizado se o modelo permitir, a menos que você tenha escolhido Bruto manualmente nesse bloco. Normalizado fica indisponível quando o bloco não tem modelo, quando o modelo não declara seu volume percebido, ou quando a correção passaria de 60 dB.

### Um pedal antes do amplificador

Se você colocar um modelo de pedal antes de um modelo de amplificador, passe o bloco do pedal para Bruto. Em Normalizado, seu nível de saída muda, e o amplificador deixa de ser atacado como pelo pedal real.

## As respostas ao impulso

Uma resposta ao impulso é um arquivo WAV que dá ao som a cor de um gabinete ou de uma sala.

Ctrl+R, em um bloco NAM, abre o navegador de respostas ao impulso. Ele é percorrido como o dos modelos. A resposta escolhida toca depois do modelo do bloco: normalmente é um gabinete. “Ouvir sozinho” faz ouvir a resposta atrás do modelo do bloco, sem o resto da cadeia; ele fica esmaecido quando nenhum modelo está carregado antes da resposta.

Ctrl+R de novo no mesmo bloco substitui sua resposta; Ctrl+Z devolve a anterior. Ctrl+Shift+I remove a resposta de um bloco NAM.

Um bloco Convolução toca apenas uma resposta ao impulso, por exemplo uma sala ou um reverb. “Adicionar uma convolução…”, no menu Cadeia, abre o navegador e depois adiciona o bloco com o nome do arquivo. Ctrl+R substitui sua resposta; ele sempre mantém uma. Seu Mix começa em 100% para um gabinete e em 25% para uma sala: o Namplivi reconhece um gabinete quando quase toda a sua energia chega nos primeiros 100 milissegundos.

O Namplivi aceita arquivos WAV PCM de 16, 24 ou 32 bits ou de ponto flutuante de 32 bits, mono ou estéreo, de 8 a 192 kHz, com no máximo 32 MiB e no máximo 20 segundos depois de retirado o silêncio do fim.

## Os ajustes dos blocos

### Alterar um ajuste

O painel de ajustes mostra um campo para cada número, uma caixa para cada interruptor e uma lista para cada escolha.

Em um campo, Seta para cima e Seta para baixo alteram o valor em um passo pequeno, Page Up e Page Down em um passo grande. Você também pode digitar um valor, com a unidade opcional, e depois Enter. Espaço marca uma caixa. Alt+Seta para baixo abre uma lista. Esc volta ao bloco.

Um ajuste que não age no modo escolhido fica esmaecido e mantém seu valor.

### Os ajustes compactos

Os ajustes compactos mostram os ajustes do bloco em uma única linha, no lugar do painel. Ctrl+E, ou a caixa “Ajustes compactos” do menu Opções, passa de uma visualização para a outra em todo o aplicativo.

Tab, a partir da cadeia, leva à linha. Seta para a esquerda e Seta para a direita escolhem o ajuste. Seta para cima e Seta para baixo alteram o valor em um passo pequeno, Page Up e Page Down em um passo grande, Home e End o levam aos seus limites. Em um número, Enter abre um campo para digitar o valor. Esc volta ao bloco.

### O bloco NAM

- Ganho de entrada: a força com que o sinal ataca o modelo; mais ganho dá mais saturação.
- Volume de saída: o nível do bloco depois do modelo e da sua resposta ao impulso, para equilibrá-lo com os outros blocos.
- Graves, Médios, Agudos: o equalizador do bloco, sempre ativo e sem caixa. Em 5, eles deixam o som como está.
- Modo de saída do NAM: Bruto ou Normalizado.

### Boost

- Tipo: Limpo apenas aumenta o nível; Agudos corta os graves e Médios realça os médios, os dois saturando suavemente.
- Ganho de entrada: quanto o boost aumenta o nível, para empurrar o que vem depois dele.

### Delay

- Modo: Normal deixa o som onde está; Ping-pong envia os ecos de um lado para o outro; Deslocamento atrasa um lado um pouco mais que o outro.
- Tempo: o tempo entre uma nota e seu eco.
- Feedback: a parte de cada eco que volta como um novo eco; quanto maior, mais as repetições duram.
- Mix: o equilíbrio entre o som original e os ecos.
- Largura, em Ping-pong e em Deslocamento: a separação dos ecos entre os dois lados.
- Primeiro eco à direita, em Ping-pong: os ecos começam pela direita.
- Defasagem, em Deslocamento: quanto o eco de um lado chega depois do eco do outro; um pouco alarga o eco, mais o desdobra.
- Direita adiantada, em Deslocamento: o eco da direita chega primeiro.
- Predefinição: ajusta de uma vez o modo, o tempo, o feedback e o equalizador para um som conhecido, como Slapback ou Eco de fita; mudar um deles volta para Personalizado.
- Sincronizar ao andamento: o tempo vira um valor de nota, escolhido em Valor de nota. Em um software de música, o plugin segue o andamento dele; fora dele, o delay segue o próprio Andamento.
- Corte de graves e corte de agudos das repetições: tiram os graves e os agudos dos ecos, um pouco mais a cada repetição, como uma fita ou um delay analógico.
- Prateleira grave, banda média e prateleira aguda: aumentam ou diminuem os graves, os médios e os agudos dos ecos, cada um com sua frequência; a banda média tem também sua largura (Q). Em 0 dB uma banda está desligada.
- Um modelo NAM em um delay: Ctrl+M, o mesmo atalho de um bloco NAM, coloca um modelo no loop do delay. O primeiro eco e cada repetição o atravessam, como uma máquina de fita ou um circuito analógico; o som original nunca, e um delay em bypass não toca nenhum modelo. “Remover o modelo de loop do delay”, no menu Bloco, o tira.
- Empurrão e nível do modelo de loop: o quanto os ecos empurram o modelo, e depois o nível deles após ele. O modelo devolve os ecos no nível do que entra nele, acompanhado enquanto toca: eles nunca ficam mais altos que sua guitarra.
- Suas próprias predefinições de delay: “Salvar o delay como predefinição…”, no menu Bloco, guarda os ajustes do delay, sua sincronização ao andamento e seu modelo de loop com um nome; “Carregar uma predefinição de delay…” aplica uma ao delay selecionado, em um só passo de desfazer.

Suas predefinições são arquivos em Documentos/Namplivi/Delay presets: apague-as ou compartilhe-as dali. O modelo de uma predefinição só é recolocado se o arquivo dele for encontrado sem mudanças; senão o delay carrega sem ele e avisa. Com um modelo de loop, o tempo mais curto é um bloco de áudio.

### Reverb

- Tipo: Digital, Sala, Placa ou Mola.
- Decaimento: a duração do reverb.
- Amortecimento de agudos: quanto mais forte, mais escuro soa o reverb.
- Mix: o equilíbrio entre o som original e o reverb.
- Largura: a abertura do reverb à esquerda e à direita; o som original não se move.

### Compressor

O Tipo escolhe entre um compressor Pedal, com poucos ajustes simples, e um compressor Estúdio. Cada tipo mantém seus valores quando você passa para o outro.

Em Pedal:

- Sustain: quanto o compressor iguala o nível e sustenta as notas.
- Ataque: Rápido pega o início de cada nota; Lento deixa passar o ataque da palheta.
- Mix: o equilíbrio entre o som original e o som comprimido.
- Nível: o nível de saída, para compensar o que a compressão retira.

Em Estúdio:

- Predefinição: Leve, Sustain, Squash ou Limitador ajustam de uma vez o limiar, o ratio, o ataque, a liberação e o ganho de saída. Alterar um deles manualmente passa para Personalizado.
- Limiar: o nível acima do qual o compressor abaixa o som.
- Ratio: a força da redução; em 4, 4 dB acima do limiar saem como 1 dB.
- Ataque: a velocidade com que o compressor reage.
- Liberação: a velocidade com que ele solta.
- Ganho de saída: o nível depois da compressão.
- Mix: o equilíbrio entre o som original e o som comprimido.

### Noise gate

- Limiar: o nível que o sinal precisa atingir para o gate abrir; abaixo dele, o gate fecha e cala o ruído.
- Liberação: a velocidade com que o gate fecha.
- Retenção: quanto tempo o gate fica aberto, para não cortar o fim das notas.
- Faixa: quanto o gate abaixa o som quando está fechado.

### Convolução

- Nível: o nível da resposta ao impulso sozinha.
- Mix: o equilíbrio entre o som original e a resposta.

## Tocar em paralelo

Uma seção paralela divide o som entre várias vias, que tocam ao mesmo tempo. Suas vias ficam no segundo nível da árvore, e os blocos delas no terceiro.

Ctrl+Shift+B abre a caixa de diálogo “Adicionar um bloco em paralelo”. Em um bloco do primeiro nível, ela cria uma seção “Paralelo” com duas vias: o bloco original na primeira, o novo na segunda. Em uma via ou em um bloco de uma via, ela adiciona uma via depois dessa; em uma seção, uma última via. Uma seção tem no máximo oito vias, e uma via não contém seção.

Alt+Seta para a esquerda e Alt+Seta para a direita passam um bloco para o fim da via anterior ou seguinte. Uma via esvaziada desaparece. Uma seção reduzida a uma via devolve seus blocos à cadeia, se nem a seção nem essa via estiverem em bypass ou ajustadas. Tudo isso se desfaz em uma etapa.

Os ajustes de uma via:

- Volume da via: seu nível na mistura da seção.
- Pan: no centro, os dois lados tocam com volume total; para um lado, o outro abaixa, até o silêncio em 100%. A partir da cadeia, Ctrl+Shift+Seta para a esquerda e Ctrl+Shift+Seta para a direita o movem, Ctrl+Shift+Home o devolve ao centro.
- Inverter a polaridade: inverte a forma de onda da via.
- Silenciar esta via: cala a via sem removê-la.
- Ouvir só esta via: cala as outras vias da seção.
- Atraso da via: desloca o som dela em relação às outras vias.

O ajuste da seção, “Compensar diferenças de latência”, marcado de início, atrasa as vias mais rápidas para que todas fiquem no tempo.

## Salvar e abrir uma cadeia

Ctrl+S salva a cadeia; na primeira vez, o Namplivi pergunta onde. Ctrl+Shift+S a salva em outro arquivo. Ctrl+O abre uma cadeia salva. Ctrl+N esvazia a cadeia. Os arquivos de cadeia têm a extensão `.namplivi` e vão por padrão para `Documents\Namplivi\Projects`.

O arquivo guarda a cadeia, seus nomes e seus ajustes, e o local dos modelos e das respostas ao impulso, em relação à pasta do arquivo quando estão no mesmo disco. Ele não contém esses arquivos: mova a cadeia e seus arquivos juntos, senão ela não os encontra mais. Ele também não guarda a configuração de áudio, que pertence ao computador. A cada salvamento, a versão anterior se torna um arquivo `.bak`.

Um arquivo danificado é recusado, e a cadeia aberta não muda.

Antes de Ctrl+N, de Ctrl+O ou do fechamento do Namplivi, se a cadeia tiver alterações não salvas, o Namplivi pergunta se deve salvá-las. Na aba de uma faixa, Ctrl+N e Ctrl+O não perguntam nada: Ctrl+Z desfaz. Durante uma atualização, o Namplivi não pergunta nada: ele guarda as alterações e as devolve na próxima inicialização.

## TONE3000

O TONE3000 é um site gratuito de modelos e respostas ao impulso. Ele exige uma conta, também gratuita. Ctrl+T abre a janela TONE3000 do Namplivi.

### Entrar

“Entrar no TONE3000” abre o seu navegador; depois de entrar, ele leva você de volta ao Namplivi. Se isso não funcionar, “Entrar com um código” mostra um código para digitar na página de acesso do TONE3000: “Copiar o código” o copia, “Abrir a página de acesso” o copia e abre a página. O Namplivi guarda o acesso no Gerenciador de Credenciais do Windows. TONE3000, Sair do TONE3000 o esquece.

### Pesquisar

- Lista: Pesquisa, Favoritos, Em alta, Novidades ou Meus downloads no TONE3000.
- Tipo: Modelos NAM, Respostas ao impulso ou Tudo.
- Equipamento: caixas para Amplificador e gabinete, Cabeçote, Gabinete, Pedal, Equipamento de estúdio, Espaço acústico, Experimental. Espaço marca, Enter pede a lista de novo. Nenhuma caixa marcada equivale a todas.
- Arquitetura: A2, A1 ou Personalizada.
- Filtrar, em Pesquisa, Favoritos e Meus downloads: palavras, depois Enter.
- Ordenar por, apenas em Pesquisa: Relevância, Em alta, Mais recentes ou Mais baixados.

A lista “Sons” traz os resultados, e a “Ficha do som” os detalhes do som selecionado: criador, licença, número de modelos, descrição. Ctrl+D adiciona o som aos seus favoritos ou o remove deles.

### Baixar

Enter abre um som. Marque com Espaço os modelos que você quer, depois escolha o botão de download, que diz o que ele vai baixar. Um modelo já baixado traz a indicação “já baixado”. Esc cancela um download em andamento, depois volta, depois fecha a janela.

Os modelos vão para a sua pasta de modelos, as respostas ao impulso para a sua pasta de respostas ao impulso, cada som em sua própria pasta chamada “Criador - Título”.

## O plugin em um software de música

O instalador coloca o plugin VST3 na pasta VST3 do Windows. Adicione o efeito Namplivi em uma faixa do seu software de música.

A janela do plugin tem um botão “Editar no Namplivi”. Ele inicia o aplicativo se ele não estiver aberto, e abre nele uma aba para essa faixa. A aba tem o nome da faixa, seguido do nome do software de música se ele o informar; se o software não der nome à faixa, ela se chama “Instância 1”, “Instância 2”. Nessa aba, você monta a cadeia como na aba local.

Ctrl+Tab e Ctrl+Shift+Tab passam de uma aba para outra, Ctrl+1 a Ctrl+9 vão para uma aba pela sua posição. Ctrl+F4 fecha a aba de uma faixa; a aba local não se fecha.

A aba de uma faixa tem um ajuste “Modo de entrada”: Média dos dois canais, Somente esquerdo, Somente direito ou Mono duplo.

O software de música inicia o áudio e gerencia os dispositivos: F4 e F5 não servem nessa aba. Ele pode automatizar dois ajustes do plugin, Ganho de entrada e Volume de saída. A cadeia é salva com o projeto do software de música; nessa aba, Ctrl+S salva uma cópia dela em um arquivo.

Uma instância que não está vinculada a nenhum aplicativo não tem silenciamento de emergência: use então os comandos do seu software de música.

O aplicativo e o plugin precisam ser da mesma versão. O instalador instala os dois juntos.

## Os ajustes do aplicativo

### Áudio

F4 abre a configuração de áudio:

- Driver ASIO, e o botão “Painel do driver…”, que abre os ajustes do driver;
- Taxa de amostragem em hertz; a cadeia sempre funciona a 48 kHz e o Namplivi converte as outras taxas;
- Período solicitado em amostras;
- Canal de entrada;
- Dispositivo de saída: as saídas do driver ASIO, ou um dispositivo do Windows, que acrescenta latência;
- Canal de saída esquerdo e Canal de saída direito;
- os botões “Atualizar dispositivos”, “Aplicar” e “Cancelar”.

O Namplivi guarda essa configuração para as próximas inicializações. Se o driver desaparecer, por exemplo quando a interface é desconectada, o Namplivi o reabre sozinho quando ele volta.

Ctrl+I abre a janela “Estado do áudio e do modelo”: o driver, a taxa de amostragem e o período efetivos, a latência total, os níveis de pico, a carga, os erros e o modelo do bloco selecionado. Esc a fecha.

Ctrl+L abre o medidor numérico do bloco NAM selecionado. “Medir dois segundos” mede os níveis na entrada do Namplivi, na entrada do modelo e na saída do bloco. O áudio precisa estar iniciado.

### Idioma

O Namplivi fala alemão, inglês, espanhol, francês, italiano, japonês e português do Brasil. Ele usa o idioma do Windows, ou o inglês se o Windows usar outro. O submenu Opções, Idioma o muda na hora, e o Namplivi lembra sua escolha.

### Pastas

Opções, Pastas… escolhe a pasta dos modelos e a pasta das respostas ao impulso. Por padrão, são `Documents\Namplivi\Models` e `Documents\Namplivi\Impulse responses`. Mudar de pasta não move nenhum arquivo.

### Atualizações

Na inicialização, o Namplivi procura uma versão mais recente e a oferece a você se encontrar uma. Ajuda, Procurar atualizações… faz a mesma busca a qualquer momento. Se você aceitar, o Namplivi baixa a versão, verifica sua assinatura, fecha, a instala e reinicia.

### Relatar um problema

Relate um problema nas [Issues](https://github.com/thyhellcat/namplivi/issues) do Namplivi. Anexe o arquivo `namplivi.log`: Ajuda, Abrir a pasta do registro abre a pasta dele, com o arquivo selecionado. Antes de reproduzir o problema, marque Ajuda, Diário detalhado: o arquivo dirá mais.

## O Namplivi no Mac

O Namplivi também funciona no macOS 11 ou posterior, em um Mac com processador Apple Silicon. Os Macs com processador Intel não são suportados. O som passa pelo Core Audio, a fala pelo VoiceOver.

No resto deste manual, as teclas são as do Windows. No Mac, Command substitui Ctrl e Option substitui Alt; quando Command tomaria um atalho do macOS, o Namplivi usa a tecla Control. O próximo capítulo traz as teclas do Mac.

### A configuração de áudio no Mac

“Ajustes…”, no menu Namplivi, abre a configuração de áudio, assim como <!-- settings-chord-mac --> e F4:

- Dispositivo de entrada: aquele por onde entra a guitarra, por exemplo sua interface de áudio. A lista mostra apenas os dispositivos que gravam;
- Dispositivo de saída: aquele para onde vai o som. Escolher a entrada coloca aqui o mesmo dispositivo quando ele reproduz; depois você pode escolher outro;
- Taxa de amostragem em hertz e Período solicitado em amostras, como no Windows;
- Canal de entrada, entre os canais do dispositivo de entrada;
- Canal de saída esquerdo e Canal de saída direito, entre os canais do dispositivo de saída;
- os botões “Atualizar dispositivos”, “Aplicar” e “Cancelar”.

Um dispositivo de saída diferente do de entrada acrescenta latência; o Namplivi mantém os dois em sincronia. Uma única interface para entrada e saída dá a menor latência.

Na primeira vez que o Namplivi abre um dispositivo de entrada, o macOS pede acesso ao microfone. Permita: sem esse acesso, o som da guitarra não entra.

### As teclas de função

O Namplivi usa as teclas de função: F1 para a ajuda, F2 para renomear, F4 para a configuração de áudio, F5 para iniciar o som. Na maioria dos teclados de Mac, essas teclas ajustam primeiro o brilho, o volume ou a reprodução. Segure a tecla Fn, ou globo, ao pressionar F1 para obter F1.

Para não precisar mais segurar Fn, abra Ajustes do Sistema, Teclado, Atalhos de Teclado…, Teclas de Função, e ative “Usar as teclas F1, F2, etc. como teclas de função padrão”. Fn passa então a dar o brilho e o volume.

## Os atalhos no Mac

As teclas do Mac, menu por menu:

<!-- shortcuts-mac -->

## Os atalhos

<!-- shortcuts -->
