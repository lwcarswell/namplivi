# Manuel de Namplivi

Namplivi est un pédalier de guitare construit sur Neural Amp Modeler. Il se pilote entièrement au clavier, avec un lecteur d'écran. Le dernier chapitre donne tous les raccourcis.

## Avant de commencer

Namplivi demande Windows 11 en 64 bits, sur un processeur qui gère les instructions AVX2, un pilote ASIO et un lecteur d'écran. Windows 10 devrait marcher, mais n'a pas été essayé. L'installeur se télécharge sur la [page des versions](https://github.com/thyhellcat/namplivi/releases/latest).

## La coupure d'urgence

Un larsen, ou un modèle bien plus fort que le précédent, peut sortir très fort dans un casque ou des enceintes.

Ctrl+Maj+Espace coupe le son tout de suite, sans fondu, même quand Namplivi n'a pas le focus. La coupure vaut pour l'onglet local et pour chaque instance du plugin reliée à l'application.

Un nouvel appui rend le son. Pendant 1,5 seconde après le dernier appui, un appui coupe seulement : la répétition de la touche ne rend pas le son par erreur. F5 rend aussi le son.

## Premier son

1. Lancez Namplivi.
2. F4 ouvre la configuration audio. Choisissez le pilote ASIO, le canal d'entrée de votre guitare et le périphérique de sortie, puis « Appliquer ».
3. Ctrl+B ouvre le dialogue « Ajouter un bloc ». Le type NAM est déjà choisi. Choisissez « Valider ».
4. Ctrl+M ouvre le navigateur de modèles NAM. Choisissez un modèle, puis « Charger ».
5. F5 démarre le son. Un nouvel appui sur F5 l'arrête.

Si rien ne sort, Ctrl+I montre l'état de l'audio.

## Se repérer

### La fenêtre

La fenêtre principale contient l'arbre de la chaîne, le panneau des réglages de l'élément sélectionné, le bouton « Aide clavier » et les onglets. Tab et Maj+Tab passent de l'un à l'autre. Entrée sur un bloc mène à ses réglages, Échap ramène au bloc.

Alt ouvre la barre de menus. La touche Applications ou Maj+F10 ouvre le menu contextuel de l'élément sélectionné, avec trois sous-menus : Bloc, Édition et Chaîne.

Une commande qui ne peut pas agir là où vous êtes est grisée dans les menus. Son raccourci dit pourquoi elle refuse.

### L'arbre de la chaîne

La chaîne est un arbre. Les blocs sont au premier niveau, et le son les traverse de haut en bas. Les flèches parcourent la chaîne ; Droite et Gauche ouvrent et ferment une section parallèle.

Chaque bloc a une case à cocher : cochée, le bloc joue ; décochée, il laisse passer le son sans le changer. Espace coche ou décoche. Les sections et les voies ont aussi leur case.

### F1

F1 marche partout : dans la fenêtre principale et dans chaque dialogue.

Un appui dit l'aide de l'élément qui a le focus : pour un bloc, son type et ses raccourcis ; pour un réglage, ses bornes, son unité et les touches qui le changent ; pour un bouton, ce qu'il fait.

Deux appuis rapides ouvrent cette aide dans une fenêtre, suivie de la liste de toutes les commandes, avec leurs raccourcis et si elles sont disponibles là où vous êtes. Échap ferme la fenêtre.

### La palette de recherche

Ctrl+Maj+P ouvre la palette de recherche. Tapez quelques mots : elle trouve les commandes dont le nom ou l'aide les contient. Tous les mots doivent être trouvés ; les majuscules et les accents ne comptent pas. Flèche bas ou Tab mène aux résultats, Entrée lance la commande choisie, F1 dit son aide, Échap ferme la palette.

Un premier caractère change ce qu'elle cherche :

- `@` : un bloc de la chaîne, que la palette sélectionne ;
- `#` : un réglage du bloc sélectionné, où la palette met le focus ;
- `?` : l'aide d'une commande, sans la lancer ;
- `>`, ou rien : les commandes.

### Les annonces et le Journal

Au niveau Minimal, celui de départ, Namplivi annonce les échecs, les incidents audio et la coupure d'urgence. Le niveau Normal annonce aussi le modèle ou la réponse impulsionnelle choisis, l'ouverture et l'enregistrement d'une chaîne, l'annulation et le rétablissement, le démarrage et l'arrêt de l'audio. Le sous-menu Options, Niveau d'annonces choisit le niveau.

Ctrl+J ouvre le Journal : la liste des 500 derniers événements depuis le lancement de Namplivi. Entrée ouvre le texte d'un événement. Échap ramène là où vous étiez.

## Construire une chaîne

### Ajouter un bloc

Ctrl+B ouvre le dialogue « Ajouter un bloc ». Choisissez le type, puis le nom, qui suit le type tant que vous ne le changez pas. Le bloc arrive après l'élément sélectionné, à la fin de la voie sélectionnée, ou à la fin de la chaîne si rien n'est sélectionné.

Chaque effet a aussi son raccourci direct, qui ouvre le même dialogue avec le type déjà choisi : Ctrl+Maj+O pour un boost, Ctrl+Maj+D pour un delay, Ctrl+Maj+R pour une réverbération, Ctrl+Maj+C pour un compresseur, Ctrl+Maj+G pour un noise gate. « Ajouter une convolution… », dans le menu Chaîne, ouvre directement le navigateur de réponses impulsionnelles.

### Renommer et déplacer

F2 renomme l'élément sélectionné. Deux éléments voisins ne peuvent pas porter le même nom. Quand un nom est déjà pris, l'ajout, le collage et la duplication ajoutent « (2) », « (3) ».

Alt+Haut et Alt+Bas déplacent l'élément avant ou après son voisin.

### Supprimer, copier, coller

Suppr supprime l'élément sélectionné, sans question : Ctrl+Z le rend. Le focus va à l'élément suivant, sinon au précédent, sinon au parent.

Ctrl+X coupe, Ctrl+C copie, Ctrl+V colle, Ctrl+D duplique. Ce presse-papiers est celui de la chaîne, pas celui de Windows.

Une voie ne se déplace, ne se supprime ni ne se copie seule. Une section ne se colle qu'au premier niveau.

### Annuler et rétablir

Ctrl+Z annule, Ctrl+Y rétablit. Chaque modification de la chaîne et chaque changement de réglage est une étape. Une touche tenue fait une seule étape. Chaque onglet a son propre historique.

## Les modèles NAM

Un modèle NAM est un fichier `.nam` qui reproduit le son d'un ampli ou d'une pédale réels.

### Choisir un modèle

Ctrl+M, sur un bloc NAM, ouvre le navigateur de modèles NAM. Il montre les modèles du dossier et de ses sous-dossiers. Il s'ouvre dans le dernier dossier lu, sinon dans le dossier des modèles.

Le navigateur contient, dans l'ordre :

- le dossier, que vous pouvez taper puis valider par Entrée, et les boutons « Choisir un dossier… » et « Actualiser » ;
- la recherche, qui cherche tous les mots tapés dans les noms des fichiers et des dossiers et dans les détails des modèles, sans tenir compte des majuscules ni des accents ;
- la liste des modèles ;
- les détails du modèle sélectionné : son nom, son auteur, son architecture, la fréquence attendue, les niveaux qu'il déclare. Ce que le fichier ne dit pas est « Inconnu » ;
- la taille à charger, seulement pour un modèle qui en propose plusieurs ; la plus puissante est choisie d'avance ;
- les cases « Préécoute » et « Écouter seul » ;
- les boutons « Ouvrir un fichier… », « Charger » et « Annuler ».

Ctrl+L va au dossier, Ctrl+F à la recherche, Ctrl+R relit le dossier. Flèche bas, depuis la recherche, mène à la liste. Les flèches parcourent les modèles sans les charger. Entrée ou « Charger » charge le modèle sélectionné, Échap ferme le navigateur sans rien changer.

Ctrl+M sur un bloc Boost en fait un bloc NAM, qui garde son gain.

### La préécoute

« Préécoute » est cochée au départ : le modèle sélectionné dans la liste joue tout de suite à la place de celui du bloc. « Écouter seul » fait jouer le bloc sans le reste de la chaîne. Namplivi retient ces deux choix. Une préécoute n'entre ni dans l'annulation ni dans la chaîne enregistrée.

### La fréquence d'un modèle

La chaîne tourne à 48 kHz. Un modèle qui déclare une autre fréquence est refusé.

Un modèle qui ne déclare pas sa fréquence demande votre accord avant d'être chargé à 48 kHz. Namplivi retient votre accord pour ce fichier. Dans le navigateur, la préécoute le joue sans demander ; c'est le chargement qui demande.

### Brut ou Normalisé

Le réglage « Mode de sortie NAM » d'un bloc NAM a deux valeurs. Brut joue le modèle au niveau où il a été enregistré. Normalisé ramène son volume perçu à un niveau commun, pour comparer les modèles.

Quand vous chargez un modèle, le bloc passe en Normalisé si le modèle le permet, sauf si vous avez choisi Brut à la main sur ce bloc. Normalisé est indisponible quand le bloc n'a pas de modèle, quand le modèle ne déclare pas son volume perçu, ou quand la correction dépasserait 60 dB.

### Une pédale avant l'ampli

Si vous placez un modèle de pédale avant un modèle d'ampli, passez le bloc de la pédale en Brut. En Normalisé, son niveau de sortie change, et l'ampli n'est plus attaqué comme par la vraie pédale.

## Les réponses impulsionnelles

Une réponse impulsionnelle est un fichier WAV qui donne au son la couleur d'un baffle ou d'une pièce.

Ctrl+R, sur un bloc NAM, ouvre le navigateur de réponses impulsionnelles. Il se parcourt comme celui des modèles. La réponse choisie joue après le modèle du bloc : c'est d'habitude un baffle. « Écouter seul » fait entendre la réponse derrière le modèle du bloc, sans le reste de la chaîne ; il est grisé quand aucun modèle n'est chargé avant la réponse.

Ctrl+R de nouveau sur le même bloc remplace sa réponse ; Ctrl+Z remet l'ancienne. Ctrl+Maj+I retire la réponse d'un bloc NAM.

Un bloc Convolution ne joue qu'une réponse impulsionnelle, par exemple une pièce ou une réverbération. « Ajouter une convolution… », dans le menu Chaîne, ouvre le navigateur, puis ajoute le bloc sous le nom du fichier. Ctrl+R remplace sa réponse ; il en garde toujours une. Son Mélange part de 100 % pour un baffle et de 25 % pour une pièce : Namplivi reconnaît un baffle à ce que presque toute son énergie arrive dans les 100 premières millisecondes.

Namplivi accepte les fichiers WAV PCM 16, 24 ou 32 bits ou flottants 32 bits, mono ou stéréo, de 8 à 192 kHz, de 32 Mio au plus et de 20 secondes au plus une fois le silence de la fin retiré.

## Les réglages des blocs

### Changer un réglage

Le panneau des réglages montre un champ pour chaque nombre, une case pour chaque interrupteur et une liste pour chaque choix.

Dans un champ, Haut et Bas changent la valeur d'un petit pas, Page précédente et Page suivante d'un grand pas. Vous pouvez aussi taper une valeur, l'unité facultative, puis Entrée. Espace coche une case. Alt+Bas ouvre une liste. Échap ramène au bloc.

Un réglage qui n'agit pas dans le mode choisi est grisé et garde sa valeur.

### Les réglages compacts

Les réglages compacts montrent les réglages du bloc sur une seule rangée, à la place du panneau. Ctrl+E, ou la case « Réglages compacts » du menu Options, passe d'une vue à l'autre pour toute l'application.

Tab, depuis la chaîne, mène à la rangée. Gauche et Droite choisissent le réglage. Haut et Bas changent la valeur d'un petit pas, Page précédente et Page suivante d'un grand pas, Origine et Fin la mettent à ses bornes. Sur un nombre, Entrée ouvre un champ pour taper la valeur. Échap ramène au bloc.

### Le bloc NAM

- Gain d'entrée : la force avec laquelle le signal attaque le modèle ; plus de gain donne plus de saturation.
- Volume de sortie : le niveau du bloc après le modèle et sa réponse impulsionnelle, pour l'accorder aux autres blocs.
- Basses, Médiums, Aigus : l'égaliseur du bloc, toujours actif et sans case. À 5, ils laissent le son tel quel.
- Mode de sortie NAM : Brut ou Normalisé.

### Boost

- Type : Propre monte seulement le niveau ; Aigus coupe les graves et Médiums accentue les médiums, tous deux en saturant doucement.
- Gain d'entrée : de combien le boost monte le niveau, pour pousser ce qui le suit.

### Delay

- Mode : Normal laisse le son où il est ; Ping-pong envoie les échos d'un côté à l'autre ; Décalage retarde un côté un peu plus que l'autre.
- Durée : le temps entre une note et son écho.
- Réinjection : la part de chaque écho qui revient en un nouvel écho ; plus elle est grande, plus les répétitions durent.
- Mélange : l'équilibre entre le son d'origine et les échos.
- Largeur, en Ping-pong et en Décalage : la séparation des échos entre les deux côtés.
- Premier écho à droite, en Ping-pong : les échos partent de la droite.
- Écart, en Décalage : de combien l'écho d'un côté arrive après celui de l'autre ; un peu élargit l'écho, davantage le dédouble.
- Droite en avance, en Décalage : l'écho de droite arrive en premier.
- Préréglage : règle d’un coup le mode, la durée, la réinjection et l’égaliseur pour un son connu, comme Slapback ou Écho à bande ; en changer un le remet en Personnalisé.
- Synchro au tempo : la durée devient une valeur de note, choisie dans Valeur de note. Dans un logiciel de musique, le plugin suit le tempo du logiciel ; ailleurs, le delay suit son propre Tempo.
- Coupe-bas et coupe-haut des répétitions : retirent les graves et les aigus des échos, un peu plus à chaque répétition, comme une bande ou un delay analogique.
- Plateau grave, bande médium et plateau aigu : montent ou baissent les graves, les médiums et les aigus des échos, chacun avec sa fréquence ; la bande médium a aussi sa largeur (Q). À 0 dB, une bande est coupée.
- Un modèle NAM sur un delay : Ctrl+M, le même raccourci que pour un bloc NAM, place un modèle dans la boucle du delay. Le premier écho et chaque répétition le traversent, comme une machine à bande ou un circuit analogique ; le son d’origine jamais, et un delay contourné ne joue aucun modèle. « Retirer le modèle de boucle du delay », dans le menu Bloc, le retire.
- Gain d’entrée et niveau du modèle de boucle : la force avec laquelle les échos attaquent le modèle, puis leur niveau après lui. Le modèle rend les échos au niveau de ce qui y entre, mesuré à son chargement : ils ne sont jamais plus forts que votre guitare.
- Vos propres préréglages de delay : « Enregistrer le delay comme préréglage… », dans le menu Bloc, garde les réglages du delay, sa synchro au tempo et son modèle de boucle sous un nom ; « Charger un préréglage de delay… » en applique un au delay sélectionné, en une seule annulation.

Vos préréglages sont des fichiers dans Documents/Namplivi/Delay presets : supprimez-les ou partagez-les depuis là. Le modèle d’un préréglage n’est remis que si son fichier est retrouvé inchangé ; sinon le delay se charge sans lui et le dit. Avec un modèle de boucle, la durée la plus courte est d’un bloc audio.

### Réverbération

- Type : Numérique, Pièce, Plaque ou Ressort.
- Persistance : la durée de la réverbération.
- Amortissement des aigus : plus il est fort, plus la réverbération sonne sombre.
- Mélange : l'équilibre entre le son d'origine et la réverbération.
- Largeur : l'étalement de la réverbération à gauche et à droite ; le son d'origine ne bouge pas.

### Compresseur

Le Type choisit entre un compresseur Pédale, aux quelques réglages simples, et un compresseur Studio. Chaque type garde ses valeurs quand vous passez à l'autre.

En Pédale :

- Sustain : combien le compresseur égalise le niveau et tient les notes.
- Attaque : Rapide saisit le début de chaque note ; Lente laisse passer l'attaque du médiator.
- Mélange : l'équilibre entre le son d'origine et le son compressé.
- Niveau : le niveau de sortie, pour compenser ce que la compression retire.

En Studio :

- Préréglage : Léger, Sustain, Squash ou Limiteur règlent d'un coup le seuil, le ratio, l'attaque, le relâchement et le gain de sortie. En changer un à la main passe à Personnalisé.
- Seuil : le niveau au-dessus duquel le compresseur baisse le son.
- Ratio : la force de la réduction ; à 4, 4 dB au-dessus du seuil ressortent en 1 dB.
- Attaque : la vitesse à laquelle le compresseur réagit.
- Relâchement : la vitesse à laquelle il relâche.
- Gain de sortie : le niveau après la compression.
- Mélange : l'équilibre entre le son d'origine et le son compressé.

### Noise gate

- Seuil : le niveau que le signal doit atteindre pour que le gate s'ouvre ; en dessous, il se ferme et fait taire le bruit.
- Relâchement : la vitesse à laquelle le gate se ferme.
- Maintien : combien de temps le gate reste ouvert, pour ne pas couper la fin des notes.
- Plage : de combien le gate baisse le son quand il est fermé.

### Convolution

- Niveau : le niveau de la réponse impulsionnelle seule.
- Mélange : l'équilibre entre le son d'origine et la réponse.

## Jouer en parallèle

Une section parallèle partage le son entre plusieurs voies, qui jouent en même temps. Ses voies sont au deuxième niveau de l'arbre, et leurs blocs au troisième.

Ctrl+Maj+B ouvre le dialogue « Ajouter un bloc en parallèle ». Sur un bloc du premier niveau, il crée une section « Parallèle » à deux voies : le bloc d'origine dans la première, le nouveau dans la seconde. Sur une voie ou un bloc d'une voie, il ajoute une voie après celle-ci ; sur une section, une dernière voie. Une section a huit voies au plus, et une voie ne contient pas de section.

Alt+Gauche et Alt+Droite font passer un bloc à la fin de la voie précédente ou suivante. Une voie vidée disparaît. Une section réduite à une voie rend ses blocs à la chaîne, si ni la section ni cette voie ne sont contournées ou réglées. Tout cela s'annule en une étape.

Les réglages d'une voie :

- Volume de la voie : son niveau dans le mélange de la section.
- Panoramique : au centre, les deux côtés jouent à plein volume ; vers un côté, l'autre baisse, jusqu'au silence à 100 %. Depuis la chaîne, Ctrl+Maj+Gauche et Ctrl+Maj+Droite le déplacent, Ctrl+Maj+Origine le remet au centre.
- Inverser la polarité : retourne la forme d'onde de la voie.
- Couper cette voie : la fait taire sans la retirer.
- Écouter cette voie seule : fait taire les autres voies de la section.
- Retard de la voie : décale son son par rapport aux autres voies.

Le réglage de la section, « Compenser les différences de latence », coché au départ, retarde les voies les plus rapides pour que toutes restent en temps.

## Enregistrer et ouvrir une chaîne

Ctrl+S enregistre la chaîne ; la première fois, Namplivi demande où. Ctrl+Maj+S l'enregistre dans un autre fichier. Ctrl+O ouvre une chaîne enregistrée. Ctrl+N vide la chaîne. Les fichiers de chaîne portent l'extension `.namplivi` et vont par défaut dans `Documents\Namplivi\Projects`.

Le fichier garde la chaîne, ses noms et ses réglages, et l'emplacement des modèles et des réponses impulsionnelles, par rapport au dossier du fichier quand ils sont sur le même disque. Il ne contient pas ces fichiers : déplacez la chaîne et ses fichiers ensemble, sinon elle ne les trouve plus. Il ne garde pas non plus la configuration audio, qui appartient à l'ordinateur. À chaque enregistrement, la version précédente devient un fichier `.bak`.

Un fichier abîmé est refusé, et la chaîne ouverte ne change pas.

Avant Ctrl+N, Ctrl+O ou la fermeture de Namplivi, si la chaîne a des modifications non enregistrées, Namplivi demande s'il faut les enregistrer. Dans l'onglet d'une piste, Ctrl+N et Ctrl+O ne demandent rien : Ctrl+Z annule. Pendant une mise à jour, Namplivi ne demande rien : il met les modifications de côté et les rend au démarrage suivant.

## TONE3000

TONE3000 est un site gratuit de modèles et de réponses impulsionnelles. Il demande un compte, gratuit lui aussi. Ctrl+T ouvre la fenêtre TONE3000 de Namplivi.

### Se connecter

« Se connecter à TONE3000 » ouvre votre navigateur ; une fois connecté, il vous renvoie à Namplivi. Si cela ne marche pas, « Se connecter par un code » affiche un code à taper sur la page de connexion de TONE3000 : « Copier le code » le copie, « Ouvrir la page de connexion » le copie et ouvre la page. Namplivi garde la connexion dans le gestionnaire d'identifiants de Windows. TONE3000, Se déconnecter de TONE3000 l'oublie.

### Chercher

- Liste : Recherche, Favoris, Tendances, Nouveautés ou Mes téléchargements sur TONE3000.
- Type : Modèles NAM, Réponses impulsionnelles ou Tout.
- Matériel : des cases pour Ampli et baffle, Tête d'ampli, Baffle, Pédale, Matériel de studio, Espace acoustique, Expérimental. Espace coche, Entrée relance la liste. Aucune case cochée vaut toutes.
- Architecture : A2, A1 ou Personnalisée.
- Filtrer, en Recherche, Favoris et Mes téléchargements : des mots, puis Entrée.
- Trier par, en Recherche seulement : Pertinence, Tendance, Plus récents ou Plus téléchargés.

La liste « Sons » donne les résultats, et la « Fiche du son » les détails du son sélectionné : créateur, licence, nombre de modèles, description. Ctrl+D ajoute le son à vos favoris ou l'en retire.

### Télécharger

Entrée ouvre un son. Cochez avec Espace les modèles que vous voulez, puis choisissez le bouton de téléchargement, qui dit ce qu'il va prendre. Un modèle déjà téléchargé porte la mention « déjà téléchargé ». Échap annule un téléchargement en cours, puis revient en arrière, puis ferme la fenêtre.

Les modèles vont dans votre dossier des modèles, les réponses impulsionnelles dans votre dossier des réponses impulsionnelles, chaque son dans son propre dossier nommé « Créateur - Titre ».

## Le plugin dans un logiciel de musique

L'installeur met le plugin VST3 dans le dossier VST3 de Windows. Ajoutez l'effet Namplivi sur une piste de votre logiciel de musique.

La fenêtre du plugin a un bouton « Éditer dans Namplivi ». Il lance l'application si elle n'est pas ouverte, et lui ouvre un onglet pour cette piste. L'onglet porte le nom de la piste, suivi du nom du logiciel de musique s'il le donne ; si le logiciel ne nomme pas la piste, il s'appelle « Instance 1 », « Instance 2 ». Dans cet onglet, vous construisez la chaîne comme dans l'onglet local.

Ctrl+Tab et Ctrl+Maj+Tab passent d'un onglet à l'autre, Ctrl+1 à Ctrl+9 vont à un onglet par sa place. Ctrl+F4 ferme l'onglet d'une piste ; l'onglet local ne se ferme pas.

L'onglet d'une piste a un réglage « Mode d'entrée » : Moyenne des deux canaux, Gauche seul, Droite seul ou Double mono.

Le logiciel de musique démarre l'audio et gère les périphériques : F4 et F5 ne servent pas dans cet onglet. Il peut automatiser deux réglages du plugin, Gain d'entrée et Volume de sortie. La chaîne s'enregistre avec le projet du logiciel de musique ; dans cet onglet, Ctrl+S en enregistre une copie dans un fichier.

Une instance qui n'est reliée à aucune application n'a pas de coupure d'urgence : servez-vous alors des commandes de votre logiciel de musique.

L'application et le plugin doivent être de la même version. L'installeur met en place les deux ensemble.

## Les réglages de l'application

### Audio

F4 ouvre la configuration audio :

- Pilote ASIO, et le bouton « Panneau du pilote… » qui ouvre les réglages du pilote ;
- Fréquence en hertz ; la chaîne tourne toujours à 48 kHz et Namplivi convertit les autres fréquences ;
- Période demandée en échantillons ;
- Canal d'entrée ;
- Périphérique de sortie : les sorties du pilote ASIO, ou un périphérique de Windows, qui ajoute de la latence ;
- Canal de sortie gauche et Canal de sortie droite ;
- les boutons « Actualiser les périphériques », « Appliquer » et « Annuler ».

Namplivi garde cette configuration pour les prochains démarrages. Si le pilote disparaît, par exemple quand l'interface est débranchée, Namplivi le rouvre de lui-même quand il revient.

Ctrl+I ouvre la fenêtre « État audio et modèle » : le pilote, la fréquence et la période effectives, la latence totale, les niveaux de crête, la charge, les erreurs et le modèle du bloc sélectionné. Échap la ferme.

Ctrl+L ouvre le relevé numérique du bloc NAM sélectionné. « Relever deux secondes » mesure les niveaux à l'entrée de Namplivi, à l'entrée du modèle et à la sortie du bloc. L'audio doit être démarré.

### Langue

Namplivi parle allemand, anglais, espagnol, français, italien, japonais et portugais du Brésil. Il prend la langue de Windows, ou l'anglais si Windows en parle une autre. Le sous-menu Options, Langue en change tout de suite, et Namplivi retient votre choix.

### Dossiers

Options, Dossiers… choisit le dossier des modèles et le dossier des réponses impulsionnelles. Par défaut, ce sont `Documents\Namplivi\Models` et `Documents\Namplivi\Impulse responses`. Changer de dossier ne déplace aucun fichier.

### Mises à jour

Au démarrage, Namplivi cherche une version plus récente et vous la propose s'il en trouve une. Aide, Rechercher les mises à jour… fait la même recherche à tout moment. Si vous acceptez, Namplivi télécharge la version, vérifie sa signature, se ferme, l'installe et redémarre.

### Signaler un problème

Signalez un problème dans les [Issues](https://github.com/thyhellcat/namplivi/issues) de Namplivi. Joignez le fichier `namplivi.log` : Aide, Ouvrir le dossier du journal de diagnostic ouvre son dossier, le fichier sélectionné. Avant de reproduire le problème, cochez Aide, Journal détaillé : le fichier en dira davantage.

## Namplivi sur Mac

Namplivi tourne aussi sur macOS 11 ou plus récent, sur un Mac à processeur Apple Silicon. Les Mac à processeur Intel ne sont pas pris en charge. Le son passe par Core Audio, la parole par VoiceOver.

Ailleurs dans ce manuel, les touches sont celles de Windows. Sur Mac, Commande remplace Ctrl et Option remplace Alt ; quand Commande prendrait un raccourci de macOS, Namplivi prend la touche Contrôle. Le chapitre suivant donne les touches du Mac.

### La configuration audio sur Mac

« Réglages… », dans le menu Namplivi, ouvre la configuration audio, comme <!-- settings-chord-mac --> et F4 :

- Périphérique d'entrée : celui par lequel arrive la guitare, par exemple votre interface audio. La liste ne montre que les périphériques qui enregistrent ;
- Périphérique de sortie : celui où va le son. Choisir l'entrée y met le même périphérique quand il joue ; vous pouvez en choisir un autre ensuite ;
- Fréquence en hertz et Période demandée en échantillons, comme sous Windows ;
- Canal d'entrée, parmi les canaux du périphérique d'entrée ;
- Canal de sortie gauche et Canal de sortie droite, parmi les canaux du périphérique de sortie ;
- les boutons « Actualiser les périphériques », « Appliquer » et « Annuler ».

Un périphérique de sortie autre que celui d'entrée ajoute de la latence ; Namplivi garde les deux en phase. Une seule interface pour l'entrée et la sortie donne la latence la plus courte.

La première fois que Namplivi ouvre un périphérique d'entrée, macOS demande l'accès au micro. Acceptez : sans cet accès, le son de la guitare n'arrive pas.

### Les touches de fonction

Namplivi se sert des touches de fonction : F1 pour l'aide, F2 pour renommer, F4 pour la configuration audio, F5 pour démarrer le son. Sur la plupart des claviers de Mac, ces touches règlent d'abord la luminosité, le volume ou la lecture. Tenez la touche Fn, ou globe, en pressant F1 pour obtenir F1.

Pour ne plus tenir Fn, ouvrez Réglages Système, Clavier, Raccourcis clavier…, Touches de fonction, et activez « Utiliser les touches F1, F2 etc. comme des touches de fonction standard ». Fn donne alors la luminosité et le volume.

## Les raccourcis sur Mac

Les touches du Mac, menu par menu :

<!-- shortcuts-mac -->

## Les raccourcis

<!-- shortcuts -->
