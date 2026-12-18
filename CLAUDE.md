# Ruche — Cahier des charges

> Ce fichier sert de référence à Claude Code pour développer l'application.
> **Ruche** : une application qui regroupe plein de petites apps travaillant ensemble. Identifiant technique : `ruche` (identifier Tauri : `fr.noann.ruche`).
> La maquette validée est `docs/maquette.html` (à ouvrir dans un navigateur) avec ses captures dans `docs/apercus/`.
> Les images d'inspiration sont dans `docs/references/` (sur le PC seulement, hors dépôt : captures d'autres produits).

---

## 1. Objectif

Application de bureau **Windows**, installable, qui regroupe au même endroit tout ce dont un étudiant a besoin :

1. **Applications intégrées** : Mail, Chat (Discord…), Drive, Notes, et d'autres à venir.
2. **Espaces web intégrés** : des sites affichés *dans* l'application (Ynov…), avec leur session conservée.
3. **Applications favorites** : lancer en un clic les logiciels installés sur le PC.
4. **Environnement de dev** : services locaux (Apache, PHP, SQL…), projets reliés en quelques clics, explorateur de bases de données locales ou distantes.
5. **Boîte à outils** : catalogue de logiciels utiles pour un étudiant en informatique.
6. **Paramètres** : polices, thèmes, logo de l'application, avatar du compte.
7. **Profils** École / Entreprise / Perso, **centre de notifications** commun, **accueil en blocs déplaçables**.

L'application est **modulaire** : chaque module peut être activé ou désactivé dans les paramètres (voir 6.0).

L'application doit rester **légère, rapide et peu gourmande** en mémoire.

Utilisateur : étudiant en Bachelor Informatique (Ynov Campus), en alternance, issu d'un BTS SIO SLAM.

---

## 2. Stack technique

| Élément | Choix |
|---|---|
| Framework desktop | **Tauri 2** (cœur Rust, rendu via WebView2 sur Windows) |
| Backend | **Rust** (commandes Tauri) |
| Frontend | **React + TypeScript + Vite** |
| Style | **Tailwind CSS**, avec les tokens de la section 4 |
| Icônes | **lucide-react** |
| Police | **Inter** (paquet `@fontsource/inter`, embarquée localement, pas de CDN) |
| Persistance | `tauri-plugin-store` (JSON dans le dossier de données de l'app) |
| Cible | **Windows 10/11 uniquement** |

Les sites intégrés nécessitent des **webviews enfants natives**. Ça passe par la feature Cargo `unstable` de Tauri :

```toml
tauri = { version = "2", features = ["unstable"] }
```

---

## 3. Lancement et profils de compilation

**Pendant le développement, lancer uniquement en mode dev :**

```bash
npm run tauri dev
```

- Ne pas lancer de build release pendant le développement : c'est long et inutile.
- La release (`npm run tauri build`, installeur NSIS/MSI) se fera uniquement pour la version finale.

Profils à mettre dans `src-tauri/Cargo.toml` :

```toml
# Dev : compilation rapide de notre code, dépendances optimisées une seule fois
[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3

# Release : version finale uniquement
[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
strip = true
panic = "abort"
```

---

## 4. Design system

Inspirations :
- **Notion** : barre latérale hiérarchique, sections repliables, sobriété.
- **Frame.io** (l'application, pas le site web) : thème très sombre, cartes, accent violet.
- **Le tableau de bord de `docs/references/`** : à copier pour la barre latérale, l'écriture et les badges.

Ne reprendre **aucun logo ni aucune marque** de ces produits : seulement l'esprit visuel.

### Couleurs (thème sombre par défaut)

```css
--bg:          #0a0a0b;  /* fond de la zone principale */
--sidebar:     #0e0e10;  /* barre latérale */
--surface:     #151517;  /* cartes, champs */
--surface-2:   #1c1c1f;  /* survol de carte, onglet actif, élément actif */
--hover:       #1a1a1d;  /* survol des éléments de liste */
--border:      #232327;
--text:        #ededef;  /* texte principal, presque blanc */
--text-2:      #a1a1a8;  /* texte secondaire */
--text-3:      #6b6b73;  /* libellés de section, métadonnées */
--accent:      #7c6cff;  /* violet : bouton principal, indicateur actif */
--accent-soft: rgba(124,108,255,.16);
--red:         #e5484d;  /* badges de notification (compteurs) */
--yellow:      #f5b83d;  /* favoris, badge « Gratuit étudiant », badge spécial */
--green:       #3dd68c;  /* point de statut « connecté » */
```

### Typographie

- Police : **Inter**, avec repli sur `Segoe UI`.
- Éléments de la barre latérale : 14,5 px, graisse 500, couleur `--text`.
- Libellés de section : 11 px, graisse 600, MAJUSCULES, `letter-spacing: .06em`, couleur `--text-3`.
- Titre de page : 26 px, graisse 700, `letter-spacing: -.02em`.
- Texte courant : 14 px.

### Formes et espacements

- Rayons : 7–8 px pour les éléments et boutons, 10 px pour les cartes.
- Hauteur des éléments de la barre latérale : 38 px. Barre de titre : 52 px.
- Bordures fines de 1 px `--border`. Pas d'ombres lourdes.

### Composants

- **Élément de barre latérale** : icône lucide 18 px + libellé + optionnellement un badge à droite, ou un chevron `>` s'il y a des sous-éléments.
  - Actif : fond `--surface-2` et barre verticale violette de 3 px collée au bord gauche.
- **Badges** :
  - rouge plein avec chiffre blanc (notifications) ;
  - jaune (spécial) ;
  - gris sans fond (simple compteur).
- **Fil d'Ariane** : `Section > Icône + Page courante`. La page courante est en blanc graisse 600, le reste en `--text-2`, avec des chevrons en `--text-3`.
- **Recherche globale** : champ centré dans la barre de titre, avec l'indication `Ctrl K` à droite. Le raccourci `Ctrl+K` donne le focus au champ.
- **Onglets de vue** (Liste / Grille, Favoris / Toutes) : boutons bordés, l'actif sur fond `--surface-2`.
- **Bouton principal** : fond `--accent`, texte blanc, graisse 600.
- **Carte** : fond `--surface`, bordure `--border`. Au survol : fond `--surface-2` et bordure un peu plus claire.

---

## 5. Structure de l'interface

```
┌───────────────┬──────────────────────────────────────────────────────┐
│ [R] Ruche [◧] │ Fil d'Ariane   [ 🔍 Rechercher…   Ctrl K ]  🔔 ─ □ ✕ │ ← barre de titre perso (zone de déplacement)
│               ├──────────────────────────────────────────────────────┤
│ Accueil       │                                                      │
│               │                                                      │
│ INTÉGRÉES     │              Contenu de la vue active                │
│ Mail     ✦1 >│        (ou webview native pour un espace web)        │
│ Chat      16 >│                                                      │
│ Drive      >  │                                                      │
│ Notes      >  │                                                      │
│               │                                                      │
│ ESPACES       │                                                      │
│ Ynov       >  │                                                      │
│ + Nouvelle    │                                                      │
│   catégorie   │                                                      │
│               │                                                      │
│ DÉVELOPPEMENT │                                                      │
│ Services  ●2  │                                                      │
│ Projets    >  │                                                      │
│ Databases  >  │                                                      │
│               │                                                      │
│ APPLICATIONS  │                                                      │
│ VS Code       │                                                      │
│ PhpStorm      │                                                      │
│ …             │                                                      │
│ Toutes les    │                                                      │
│ applications >│                                                      │
│               │                                                      │
│ OUTILS        │                                                      │
│ Boîte à       │                                                      │
│ outils     13 │                                                      │
├───────────────┤                                                      │
│ (N) @noann ☀⚙⏻│                                                      │
└───────────────┴──────────────────────────────────────────────────────┘
```

- **Fenêtre sans décorations Windows** (`decorations: false`), avec une barre de titre personnalisée :
  - `data-tauri-drag-region` sur la barre pour déplacer la fenêtre ;
  - boutons réduire, agrandir et fermer à droite (le bouton fermer devient rouge `#c42b1c` au survol).
- **Barre latérale** :
  - largeur 260 px ;
  - réductible à 64 px en mode icônes seules, via le bouton en haut ;
  - l'état réduit/déplié est mémorisé.
- **Pied de la barre latérale** : avatar, pseudo, bouton thème, paramètres, quitter.

---

## 6. Modules

> La maquette `docs/maquette.html` date d'avant l'ajout des modules 6.7 à 6.14. Elle fait foi pour le **style**, pas pour la liste des modules : c'est la barre latérale de la section 5 qui fait foi.

### 6.0 Système de modules

- Chaque fonctionnalité (Mail, Chat, Drive, Notes, Services, Projets, Databases, Boîte à outils…) est un **module** indépendant.
- Un module déclare :
  - son identifiant, son nom, son icône ;
  - sa section dans la barre latérale ;
  - sa vue ;
  - ses commandes Rust ;
  - ses badges éventuels.
- Les modules s'activent et se désactivent dans **Paramètres > Modules**. Un module désactivé disparaît de la barre latérale.
- But : pouvoir ajouter un module sans toucher au reste.

### 6.1 Accueil en blocs (validé)

L'accueil est un **tableau de bord composé de blocs (widgets) déplaçables**, comme dans Notion.

- En haut : titre « Bonjour {prénom} » et une phrase d'accroche.
- **Chaque module peut fournir un ou plusieurs blocs**, déclarés dans son entrée du registre (6.0).
- **Fonctions** :
  - glisser-déposer pour réorganiser les blocs ;
  - redimensionner (petit / moyen / large) ;
  - masquer un bloc ;
  - bouton « Ajouter un bloc » qui liste les blocs disponibles.
- La disposition est **mémorisée par profil** (6.15).
- Bibliothèque conseillée : `@dnd-kit` (léger) ou `react-grid-layout`.

Blocs disponibles au départ (disposition par défaut dans cet ordre) :

| Bloc | Module | Contenu |
|---|---|---|
| Applications favorites | Applications | Grille de cartes : icône réelle, nom, nom de l'exe, étoile, bouton « Lancer » au survol |
| Espaces web | Espaces | Une carte par espace (icône, nom, adresse, badge, point de statut vert), puis une carte en pointillés « Nouvelle catégorie » |
| Mails non lus | Mail | Nombre de non-lus par compte, clic pour ouvrir le compte |
| Services | Services | Services en marche et arrêtés, boutons démarrer / arrêter |
| Projets récents | Projets | Derniers projets ouverts, bouton « Lancer le projet » |
| Notifications récentes | Notifications | Les 5 dernières notifications (6.16) |

### 6.2 Espaces web et webviews (Ynov, et moteur commun de Mail, Chat, Drive)

Un espace web est un site affiché **dans** l'application.

- Chaque espace est une **webview enfant native** (`Window::add_child`, feature `unstable`). Elle est positionnée exactement sur la zone de contenu, sous la barre d'outils web.
  - **Ne pas utiliser d'`<iframe>`** : Discord et beaucoup de sites refusent d'être intégrés en iframe.
- **Barre d'outils web** :
  - précédent, suivant, recharger ;
  - adresse en lecture seule, avec un cadenas vert ;
  - bouton « Ouvrir dans le navigateur ».
- **Session conservée** : les cookies et la connexion survivent au redémarrage de l'app (dossier de données WebView2 persistant).
- **Changement de vue** : dans une même section (Mail, Chat, Drive, une catégorie d'espaces, MCD), les webviews sont **masquées et affichées** (`hide()` / `show()`). En changeant de section, celles des autres sections sont **fermées** pour économiser la RAM (choix de l'utilisateur, 19/11/2026) ; la session reste dans leur dossier de données.
- **Redimensionnement** : quand la fenêtre change de taille ou que la barre latérale se réduit, on recalcule la position et la taille des webviews.
- **Badge Discord** : lire le titre de la page (ex. `(3) Discord`) pour afficher le nombre de non-lus dans la barre latérale.
- **Icône d'un espace** : favicon du site si possible, sinon icône lucide.

Espaces au départ (Discord est rangé dans le module Chat, 6.8, mais utilise le même moteur de webview) :

| Espace | URL | Remarque |
|---|---|---|
| Discord | `https://discord.com/app` | badge de non-lus |
| Ynov | `https://www.ynov.com` | sous-sites **ajoutés par l'utilisateur** : bouton « + » sous l'espace (nom + adresse), affichés en sous-éléments, en webview avec leur session. Valable pour tout espace web, pas seulement Ynov. |

### 6.3 Catégories (à définir)

- Un bouton **« Nouvelle catégorie »** existe dans la barre latérale (section Espaces) et sur l'accueil.
- **Décidé : une catégorie est un groupe d'espaces web.**
  - « Nouvelle catégorie » crée un dossier nommé (icône, couleur) dans la section Espaces.
  - On y range des espaces web (ex. « Cours » : Moodle, Teams…).
  - Un clic sur la catégorie affiche les cartes de ses espaces, comme Mail et Chat : rien n'est chargé avant le clic sur une carte.
  - Les catégories dépendent du profil.

### 6.4 Applications favorites (Windows)

- **Détection des applications installées** : analyse des raccourcis `.lnk` du menu Démarrer, côté Rust :
  - `%ProgramData%\Microsoft\Windows\Start Menu\Programs`
  - `%AppData%\Microsoft\Windows\Start Menu\Programs`
- Résoudre la cible de chaque `.lnk`, ignorer les désinstalleurs et les doublons.
- **Ajout manuel** : bouton « Ajouter un .exe », qui ouvre un sélecteur de fichier (`tauri-plugin-dialog`).
- **Icônes** : extraire l'icône réelle de l'exe, la mettre en cache en PNG dans le dossier de données de l'app.
- **Lancement** : `ShellExecuteW` ou `std::process::Command`, sans bloquer l'interface.
- **Favoris** : étoile pour ajouter ou retirer.
  - Les favoris apparaissent dans la section **APPLICATIONS** de la barre latérale et sur l'accueil.
  - Ordre modifiable par glisser-déposer (plus tard).
- **Vue « Toutes les applications »** :
  - onglets Favoris / Toutes ;
  - bouton « Analyser le menu Démarrer » ;
  - bouton « Ajouter un .exe ».

### 6.5 Boîte à outils

Catalogue de logiciels recommandés, avec une vue liste (par défaut) et une vue grille. Chaque ligne affiche : nom, description, catégorie, badge « Gratuit étudiant ». Un clic ouvre le site dans le navigateur.

Données initiales :

| Nom | Catégorie | Description | Gratuit étudiant | URL |
|---|---|---|---|---|
| Notion | Organisation | Notes, wiki perso, suivi des cours et de l'alternance. | oui | https://notion.so |
| Obsidian | Organisation | Notes Markdown locales avec liens entre elles. | oui | https://obsidian.md |
| Todoist | Organisation | Gestion des tâches et des deadlines. | non | https://todoist.com |
| VS Code | Développement | Éditeur polyvalent avec beaucoup d'extensions. | oui | https://code.visualstudio.com |
| JetBrains | Développement | IntelliJ, PhpStorm, WebStorm, DataGrip. | oui | https://jetbrains.com/student |
| GitHub | Développement | Versionner ton code + Student Developer Pack. | oui | https://education.github.com/pack |
| Docker | Développement | Environnements reproductibles. | oui | https://docker.com |
| Postman | Développement | Tester des API. | oui | https://postman.com |
| DBeaver | Développement | Client SQL universel. | oui | https://dbeaver.io |
| Figma | Conception | Maquettes UI, gratuit pour les étudiants. | oui | https://figma.com |
| draw.io | Conception | Schémas UML, MCD, architecture. | oui | https://draw.io |
| Anki | Apprentissage | Flashcards à répétition espacée. | oui | https://apps.ankiweb.net |
| Bitwarden | Utilitaires | Gestionnaire de mots de passe. | oui | https://bitwarden.com |

### 6.6 Recherche globale (Ctrl+K)

Recherche dans les applications, les espaces web et les outils. Entrée ouvre ou lance le premier résultat.

### 6.7 Mail

- Module intégré, dans la section **INTÉGRÉES**, avec un chevron `>` : **un sous-élément par compte**.
- Comptes au départ :

| Compte | Usage | URL webview |
|---|---|---|
| Outlook | École (Microsoft 365 Ynov) | `https://outlook.office.com/mail/` |
| Gmail | Perso | `https://mail.google.com/` |

- **Approche v1** : une **webview par compte**, avec le même moteur que les espaces web (6.2).
  - Chaque compte a son propre dossier de données, pour que les sessions ne se mélangent pas.
  - Badge de non-lus lu dans le titre de la page.
  - Le badge de Mail est la somme de tous les comptes.
- **Risque Gmail** : Google bloque parfois la connexion dans les navigateurs intégrés (« Ce navigateur ou cette application ne sont peut-être pas sécurisés »).
  - À tester tôt.
  - Si c'est bloqué : bouton « Ouvrir dans le navigateur » en repli. Plus tard, éventuellement, l'API Gmail avec une connexion OAuth via le navigateur système.

### 6.8 Chat (validé, détails à définir)

- Module intégré avec un chevron `>` : un sous-élément par service de chat.
- Discord est le premier service. Il **passe de la section Espaces à Chat**.
- Autres services (Teams, Slack, WhatsApp Web…) : ajoutés par l'utilisateur (« Ajouter un compte »), toujours en webview.
- Le badge de Chat est la somme des non-lus de tous les services.

### 6.9 Drive

- Module intégré avec un chevron `>` : un sous-élément par drive.
- **OneDrive (principal)** : l'utilisateur est déjà connecté à OneDrive dans Windows.
  - Pas de webview : **explorateur natif du dossier OneDrive local**.
  - Chemin lu dans les variables d'environnement `%OneDrive%`, ou `%OneDriveCommercial%` pour un compte école ou pro (s'il existe, afficher les deux).
  - Fonctions : navigation, ouverture d'un fichier avec l'application par défaut, recherche, « Afficher dans l'Explorateur ».
  - Statut de synchronisation : par fichier, d'après les attributs Windows (en ligne uniquement, toujours conservé, sur l'appareil) ; pas d'état « en cours » ni d'erreur.
- **Google Drive (secondaire)** : webview de `https://drive.google.com/`. Même risque de blocage de connexion que Gmail (6.7). Si Google Drive pour ordinateur est installé, proposer aussi son dossier local.

### 6.10 Notes (validé, détails à définir)

- Notes **Markdown locales**, stockées dans un dossier choisi par l'utilisateur, compatible Obsidian.
- Arborescence de dossiers dans un sous-menu, éditeur avec aperçu, recherche plein texte.

### 6.11 Services (environnement de dev local)

Lancer et arrêter les services de développement sans XAMPP ni Laragon ouverts.

- Services gérés : **Apache**, **PHP** (php-cgi / php-fpm ou `php -S`), **MySQL / MariaDB**, et plus tard PostgreSQL, Redis, Node.
- Pour chaque service :
  - statut avec un point (vert = en marche, gris = arrêté, rouge = erreur) ;
  - port utilisé ;
  - boutons démarrer / arrêter / redémarrer ;
  - logs en direct.
- Les chemins des binaires se configurent dans les paramètres. Détection automatique si XAMPP, Laragon ou WAMP est installé.
- **Détection de conflit de port** : signaler si le port 80 ou 3306 est déjà pris, et par quel processus.
- Le badge de la barre latérale indique le nombre de services en marche.
- Côté Rust : processus enfants suivis, arrêtés proprement à la fermeture de l'app (option « laisser tourner » dans les paramètres).

### 6.12 Projets

Relier un projet en quelques clics et tout ouvrir d'un coup.

- **Ajouter un projet** = choisir son dossier. L'app détecte :
  - le type de projet (`composer.json` = PHP/Symfony/Laravel, `package.json` = Node, `.git`…) ;
  - le README.
- **Fiche projet** :
  - dossier ;
  - éditeur préféré (VS Code / PhpStorm) ;
  - services nécessaires (ex. Apache + MySQL) ;
  - URL locale (ex. `http://localhost/mon-projet`) ;
  - base de données liée (module Databases) ;
  - dépôt Git distant.
- **Bouton « Lancer le projet »** :
  - démarre les services nécessaires ;
  - ouvre l'éditeur sur le dossier ;
  - ouvre l'URL locale.
- Infos Git affichées : branche courante, nombre de fichiers modifiés, dernier commit.
- Actions rapides : ouvrir le dossier dans l'Explorateur, ouvrir un terminal dans le dossier.

### 6.13 Databases

Voir et explorer les données de ses bases, locales ou distantes.

- **Connexions** : MySQL / MariaDB, PostgreSQL, SQLite, SQL Server (crate `tiberius` ; utilisateur vide = authentification Windows ; ni dump, ni instantané, ni import, ni données de test).
  - Champs : hôte, port, utilisateur, base.
  - **Tunnel SSH** optionnel pour les bases distantes.
- **Mots de passe stockés dans le Gestionnaire d'identification Windows** (crate `keyring`), jamais en clair dans `store.json`.
- **Explorateur** : liste des bases puis des tables, avec pour chaque table ses données paginées, sa structure (colonnes, types, clés) et ses index.
- **Éditeur SQL** : coloration syntaxique, exécution, résultats en tableau, historique des requêtes.
- **Export** des résultats en CSV / JSON, et dump `.sql` d'une base.
- **Mode lecture seule par connexion**, activé par défaut pour les connexions distantes. Demander confirmation avant `UPDATE` / `DELETE` / `DROP` sans `WHERE`.
- Fait : schéma relationnel (MCD/MLD) généré automatiquement depuis les clés étrangères.
- Côté Rust : crate `sqlx`. Les requêtes s'exécutent côté Rust, jamais depuis le frontend directement.

### 6.14 Paramètres

- **Apparence** :
  - thème (sombre, clair, personnalisé) ;
  - couleur d'accent ;
  - **police** de l'interface (Inter par défaut, liste de polices + import d'une police locale) ;
  - taille du texte ;
  - densité (compacte / confortable).
- **Identité** :
  - **logo de l'application** (image importée, affichée en haut de la barre latérale) ;
  - **avatar du compte** ;
  - prénom et pseudo.
- **Modules** : activer / désactiver chaque module (6.0), réordonner les sections de la barre latérale.
- **Développement** : chemins d'Apache, PHP, MySQL ; ports ; éditeur par défaut.
- **Système** : démarrage avec Windows, rester dans la zone de notification à la fermeture.
- **Données** : exporter / importer toute la configuration en JSON.

### 6.15 Profils (validé)

Profils **École**, **Entreprise** et **Perso**. L'utilisateur peut en créer, renommer et supprimer d'autres.

- **Ce qui dépend du profil** :
  - modules actifs ;
  - applications favorites ;
  - comptes Mail ;
  - services de Chat ;
  - espaces web ;
  - projets ;
  - connexions Databases ;
  - disposition de l'accueil ;
  - notifications affichées.
- **Ce qui est partagé** entre tous les profils : apparence (thème, police, logo), avatar, chemins des services, catalogue de la boîte à outils, applications détectées sur le PC.
- **Bascule** :
  - menu dans le pied de la barre latérale (clic sur l'avatar) qui affiche le profil actif ;
  - raccourci `Ctrl+Shift+P` ;
  - le changement est instantané, sans redémarrage.
- Chaque profil a un nom, une icône et une couleur. La couleur s'affiche en petit point à côté de l'avatar.
- Les webviews (Mail, Chat…) d'un profil inactif sont masquées, pas détruites, pour garder les sessions.
- Données : chaque élément qui dépend du profil porte un `profileId`. Un même compte peut être partagé entre plusieurs profils (`profileIds: [...]`).

### 6.16 Centre de notifications (validé)

- **Bus commun** : les modules envoient leurs notifications via `notify({ module, title, body, action, level })` et ne gèrent jamais leurs badges eux-mêmes.
  - Les badges de la barre latérale sont calculés à partir de ce bus.
  - Côté Rust, un événement Tauri `notification` permet aux tâches de fond (services, Mail…) de notifier.
- **Sources au départ** :
  - Mail : nouveaux mails, via le titre des webviews ;
  - Chat : messages non lus ;
  - Services : service arrêté de façon inattendue, conflit de port.
  - Agenda (rappels), GitHub (notifications), Docker : conteneur arrêté de lui-même (code non nul, sans `stop` ni `kill`), lu dans `/events` toutes les 15 s (`docker_died`).
- **Interface** :
  - icône cloche dans la barre de titre avec un badge rouge ;
  - panneau latéral qui s'ouvre à droite, avec la liste groupée par jour ;
  - marquer comme lu, tout marquer comme lu, effacer ;
  - un clic exécute l'action (ex. ouvrir le compte Mail concerné).
- **Notifications Windows natives** (`tauri-plugin-notification`) quand l'app est en arrière-plan. Elles s'activent ou se désactivent par module dans les paramètres.
- **Mode « Ne pas déranger »**.
- Historique conservé 30 jours, filtré par profil actif.

---

## 7. Données persistées

Fichier `store.json` dans le dossier de données de l'app (`%APPDATA%\<identifier>\`).
**Aucun mot de passe dans ce fichier** : les secrets vont dans le Gestionnaire d'identification Windows.

```jsonc
{
  "user": { "name": "Noann", "handle": "noann", "avatar": "identity/avatar.png" },
  "ui": {
    "sidebarCollapsed": false, "lastView": "home",
    "theme": "dark", "accent": "#7c6cff", "font": "Inter", "fontSize": 14, "density": "comfortable",
    "appLogo": "identity/logo.png"
  },
  "modules": { "mail": true, "chat": true, "drive": true, "notes": true, "services": true, "projects": true, "databases": true, "tools": true },
  "activeProfile": "ecole",
  "profiles": [
    { "id": "ecole", "name": "École", "icon": "graduation-cap", "color": "#7c6cff" },
    { "id": "entreprise", "name": "Entreprise", "icon": "briefcase", "color": "#3dd68c" },
    { "id": "perso", "name": "Perso", "icon": "user", "color": "#f5b83d" }
  ],
  "homeLayouts": {
    "ecole": [ { "widget": "apps.favorites", "size": "large" }, { "widget": "mail.unread", "size": "small" } ]
  },
  "notifications": { "dnd": false, "native": { "mail": true, "chat": true, "services": true } },
  "mailAccounts": [
    { "id": "outlook-ecole", "name": "Outlook (école)", "url": "https://outlook.office.com/mail/", "profileIds": ["ecole"] },
    { "id": "gmail-perso", "name": "Gmail (perso)", "url": "https://mail.google.com/", "profileIds": ["ecole"] }
  ],
  "drives": [
    { "id": "onedrive", "kind": "local", "path": "%OneDrive%" },
    { "id": "gdrive", "kind": "webview", "url": "https://drive.google.com/" }
  ],
  "chatServices": [
    { "id": "discord", "name": "Discord", "url": "https://discord.com/app" }
  ],
  "webSpaces": [
    { "id": "ynov", "name": "Ynov", "url": "https://www.ynov.com", "icon": "graduation-cap", "category": null }
  ],
  "apps": [
    { "id": "…", "name": "Visual Studio Code", "path": "C:\\…\\Code.exe", "iconCache": "icons/….png", "favorite": true, "order": 0, "source": "startmenu" }
  ],
  "services": [
    { "id": "apache", "kind": "apache", "binary": "C:\\xampp\\apache\\bin\\httpd.exe", "port": 80, "autoStart": false },
    { "id": "mysql", "kind": "mysql", "binary": "C:\\xampp\\mysql\\bin\\mysqld.exe", "port": 3306, "autoStart": false }
  ],
  "projects": [
    { "id": "…", "name": "Mon projet", "path": "C:\\dev\\mon-projet", "type": "symfony", "editor": "phpstorm",
      "services": ["apache", "mysql"], "localUrl": "http://localhost/mon-projet", "database": "local-mysql" }
  ],
  "dbConnections": [
    { "id": "local-mysql", "driver": "mysql", "host": "127.0.0.1", "port": 3306, "user": "root", "database": null,
      "ssh": null, "readOnly": false, "secretRef": "ruche/db/local-mysql" }
  ],
  "notesFolder": "C:\\Users\\…\\Notes",
  "categories": []
}
```

---

## 8. Architecture du projet

```
ruche/
├── CLAUDE.md
├── docs/
│   ├── maquette.html            # maquette de référence (style)
│   ├── apercus/                 # captures de la maquette
│   └── references/              # images d'inspiration
├── src/                         # frontend React
│   ├── main.tsx
│   ├── App.tsx
│   ├── styles/tokens.css        # variables de la section 4 (surchargées par les paramètres)
│   ├── components/              # Sidebar, SidebarItem, Badge, TitleBar, Breadcrumbs, SearchBar, Tabs, Card…
│   ├── modules/                 # un dossier par module (6.0)
│   │   ├── registry.ts          # liste des modules, sections de la barre latérale
│   │   ├── home/  mail/  chat/  drive/  notes/
│   │   ├── services/  projects/  databases/
│   │   ├── apps/  tools/  webspaces/
│   │   ├── profiles/  notifications/
│   │   └── settings/
│   ├── lib/tauri.ts             # wrappers typés des commandes Rust
│   └── data/tools.ts            # catalogue de la section 6.5
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json          # decorations: false, taille mini 960x600
    ├── capabilities/            # permissions (voir section 9)
    └── src/
        ├── main.rs
        ├── lib.rs
        ├── apps.rs              # scan menu Démarrer, icônes, lancement
        ├── webspaces.rs         # webviews enfants (espaces web, mail, chat, drive)
        ├── services.rs          # processus Apache / PHP / MySQL, ports, logs
        ├── projects.rs          # détection de type, infos Git, lancement
        ├── databases.rs         # connexions sqlx, tunnel SSH, requêtes
        ├── notes.rs             # lecture / écriture des fichiers Markdown
        └── secrets.rs           # Gestionnaire d'identification Windows (keyring)
```

Commandes Rust prévues :

- **Applications** :
  - `scan_installed_apps() -> Vec<InstalledApp>`
  - `get_app_icon(path) -> String`
  - `launch_app(path)`
- **Webviews** :
  - `show_web_space(id, url, bounds)`
  - `hide_web_space(id)`
  - `set_web_space_bounds(id, bounds)`
  - `web_space_navigate(id, action)` (`back`, `forward` ou `reload`)
- **Services** :
  - `service_start(id)`, `service_stop(id)`, `service_restart(id)`
  - `service_status() -> Vec<ServiceStatus>`
  - `port_owner(port) -> Option<ProcessInfo>`
  - événement `service-log` pour les logs en direct
- **Projets** :
  - `project_inspect(path) -> ProjectInfo`
  - `project_git_status(id)`
  - `project_launch(id)`
  - `open_in_explorer(path)`, `open_terminal(path)`
- **Databases** :
  - `db_test_connection(id)`
  - `db_list_schemas(id)`, `db_list_tables(id, schema)`, `db_table_structure(id, table)`
  - `db_query(id, sql, page)`
  - `db_export(id, query, format)`
- **Notes** :
  - `notes_tree()`, `note_read(path)`, `note_write(path, content)`, `notes_search(text)`

---

## 9. Sécurité (important)

- **Webviews externes** (espaces web, mail, chat, drive) : ce sont des **sites externes**. Elles ne doivent **avoir accès à aucune commande Tauri**.
  - Les capabilities (`src-tauri/capabilities/`) ne ciblent **que** la webview principale (label `main`).
  - Ne jamais ajouter les labels des webviews externes à une capability.
- **Lancement de programmes** : `launch_app`, `service_start` et `project_launch` n'exécutent que des chemins déjà enregistrés :
  - issus du scan ;
  - choisis par l'utilisateur via le sélecteur ;
  - configurés dans les paramètres.

  Jamais une commande ou un chemin arbitraire venant du frontend. Pas de `cmd /c` avec des chaînes concaténées.
- **Secrets** : mots de passe des bases, clés SSH, jetons. Ils vont dans le **Gestionnaire d'identification Windows** (crate `keyring`), jamais dans `store.json` ni dans les logs.
- **Bases distantes** :
  - lecture seule par défaut ;
  - confirmation explicite avant toute requête destructive ;
  - TLS activé quand le serveur le permet.
- **Export de configuration** : l'export JSON n'inclut jamais les secrets.

---

## 10. Plan de développement (ordre conseillé)

1. **Squelette** : projet Tauri 2 + React + TS + Tailwind, police Inter, tokens de couleurs, fenêtre sans décorations avec barre de titre perso.
2. **Fondations + interface statique** :
   - registre des modules ;
   - **profils** : `profileId` dans les données, profil actif, bascule (6.15) ;
   - **bus de notifications** et badges calculés à partir du bus (6.16) ;
   - barre latérale de la section 5 ;
   - fil d'Ariane, recherche ;
   - vues vides pour chaque module ;
   - style fidèle à `docs/maquette.html`.
3. **Paramètres de base** : thème, accent, police, taille du texte, logo de l'app, avatar, activation des modules.
4. **Accueil en blocs** : système de widgets, glisser-déposer, disposition par profil, puis le centre de notifications (panneau, notifications Windows). Les blocs se remplissent au fur et à mesure des modules suivants.
5. **Boîte à outils** : catalogue, vues liste/grille, ouverture dans le navigateur.
6. **Applications** : scan du menu Démarrer, icônes, lancement, favoris persistés.
7. **Webviews** : espace Ynov, Chat > Discord, Mail > Outlook école + Gmail perso, Drive > Google Drive. **Tester la connexion Google en premier** (voir 6.7). Barre d'outils web, session persistante, masquer/afficher, redimensionnement, badges.
8. **Services** : Apache, PHP, MySQL, statuts, logs, conflits de port.
9. **Projets** : ajout par dossier, détection, infos Git, bouton « Lancer le projet ».
10. **Databases** : connexions, secrets, explorateur, éditeur SQL, export.
11. **Notes** : dossier Markdown, arborescence, éditeur, recherche.
    **Drive > OneDrive** : explorateur natif du dossier OneDrive local (6.9).
12. **Recherche Ctrl+K** sur tout le contenu.
13. **Finitions** : barre latérale réductible, mémorisation de la dernière vue, démarrage avec Windows, zone de notification.

Ensuite, **uniquement à la demande de l'utilisateur** : les fonctionnalités de la section 11.

Ordre validé par l'utilisateur pour la suite (une étape à la fois, il teste entre chaque) :

1. **Dev** : terminal intégré, ports utilisés, Docker, version de PHP par projet, adresses `.test`, éditeur `.env`, GitHub.
2. Catégories (6.3) et sous-sites des espaces web (6.2).
3. Système (11.1) : raccourci global, menu de la zone de notification, sauvegarde de la configuration sur OneDrive.
4. Agenda (11.2).
5. Lien vers le projet MCD (11.3).
6. Release et installeur.
7. **Tout à la fin** : mises à jour automatiques de Ruche (`tauri-plugin-updater`, depuis les releases GitHub, installeur signé).

État (19/11/2026) : MCD/MLD intégré, agenda avec ses propres événements, espace Figma, bloc « Aujourd'hui », logs des projets, outils dev intégrés (Boîte à outils), espaces des autres catégories fermés au changement de catégorie. Ensuite : dépôt de fichiers sur la fenêtre (dossier → projet, .ics → agenda, .exe → favori, .md → Notes ; les sites intégrés reçoivent eux-mêmes leurs fichiers), liens rapides par projet, corbeille 30 jours (projets, connexions, espaces, catégories, événements ; le mot de passe d'une connexion reste dans le Gestionnaire d'identification jusqu'à la purge), verrouillage des sections sensibles (mot de passe du compte Windows, vérifié par LogonUser pour l'utilisateur courant, ou code dans le Gestionnaire d'identification ; écran de confidentialité, pas de chiffrement). Puis : projet en cours (« Lancer » bascule sur son profil et retient ce qu'il démarre ; « Terminer » l'arrête), vérification avant de fermer (fichiers modifiés et commits non poussés de tous les projets), recherche Ctrl+K étendue (lancer un projet, démarrer un service, tables des bases, événements de l'agenda). Puis : connexion Databases créée depuis le .env du projet (DATABASE_URL ou DB_*), notes du projet (dossier `Projets/<nom>` des notes), rappel de pull au lancement (fetch de 6 s au plus). Puis : avant de lancer, dépendances à installer (composer.lock ou package-lock.json plus récent que vendor/node_modules) et ports déjà pris (arrêter le processus) ; rendus liés au projet (événement de l'agenda avec `projectId`, carte « Rendus », badge sur la carte, bloc « Aujourd'hui »). Étapes 1 à 5 codées ; pour l'étape 6, l'installeur NSIS est configuré dans `tauri.conf.json` (installation par utilisateur, en français) mais pas encore construit. Reste à tester dans l'app.

Partage sur Internet (21/11/2026) : carte « Partage sur Internet » dans Services et bouton « Partager » sur la fiche projet. Pinggy (client OpenSSH de Windows, clé SSH jetable `pinggy_ed25519` dans le dossier de données, jeton requis) ou ngrok (ngrok.exe détecté dans le PATH ou choisi avec le sélecteur). Jetons dans le Gestionnaire d'identification (`ruche/tunnel/<fournisseur>`), jamais sur la ligne de commande : ngrok via `NGROK_AUTHTOKEN`, ssh via un fichier de configuration temporaire supprimé dès la connexion. Un projet est partagé par son URL locale (vhost `.test` : en-tête Host réécrit). Les tunnels s'arrêtent avec Ruche (Job) ; une connexion tombée envoie une notification.

Boîte à outils (21/11/2026) : les logiciels du catalogue s'installent et se mettent à jour avec winget (`src-tauri/src/tools.rs`, liste blanche `PACKAGES` à garder alignée sur `winget` dans `src/data/tools.ts`), un par un ou en sélection. Offres étudiantes (GitHub, JetBrains, Notion, Figma) : statut et date de fin notés à la main, notification 15 jours avant. Outil « QR code » (calculé en Rust, crate `qrcode` sans dépendances) et QR de l'adresse d'un partage sur Internet.

Fiche projet (21/11/2026) : « Zip du rendu » (fichiers suivis et nouveaux non ignorés par Git, sinon tout sauf dépendances et caches ; jamais de `.env*` hors modèles ; `database.sql` en option ; crate `zip`). Instantanés de la base liée (`snapshots/<connexion>` dans le dossier de données, 10 gardés ; restauration réservée aux bases locales hors lecture seule, après un instantané de l'état actuel). Erreurs PHP du projet en cours : journaux du projet, `logs/error.log` d'Apache, `logs/php_error_log` de PHP et sortie de `php -S`, lus toutes les 3 s ; erreur fatale dans un fichier du projet = notification, et un clic ouvre l'éditeur à la ligne.
Puis : « Préparer le rendu » (`precheck.rs` : debug oublié, jetons et clés privées dans le code, secrets dans un `.env` rendu, README, travail non commité ou non poussé, `composer validate`, fichiers trop gros ; le zip vérifie d'abord). Mode soutenance (`presentation.rs`) : lance le projet, vérifie services, base et code HTTP de l'adresse locale, remet un instantané de démo en option, puis « Ne pas déranger », sites intégrés fermés et adresse ouverte dans Edge en plein écran (`--app`, profil séparé `soutenance`) ; chrono dans la barre de titre, « Terminer » remet « Ne pas déranger » comme avant.

Outils dev (21/11/2026) : « Couleurs et contraste » (pipette EyeDropper de WebView2, conversions hex/rgb/hsl, ratio WCAG AA/AAA). « Boîte mail de dev » (carte dans Services, `devmail.rs`) : serveur SMTP sur 127.0.0.1:1025 seulement, mails en `.eml` dans `devmail` du dossier de données (200 gardés, 25 Mo au plus), lus avec `mail-parser` ; aperçu HTML dans une iframe `sandbox=""`, liens ouverts dans le navigateur ; démarrage avec Ruche si activé, notification à chaque mail. « Données de test » (`databases/fake.rs`) : remplit les tables choisies d'une base locale hors lecture seule (même règle que la restauration d'instantané) d'après le schéma (types, longueurs, ENUM, clés étrangères dans l'ordre), données françaises, mot de passe `password` (hachage bcrypt) ; instantané pris avant ; tables techniques des frameworks décochées par défaut ; connexion sans base (« Toutes ») ou PostgreSQL : base ou schéma choisi dans l'outil ; clé étrangère obligatoire vers la même table : la première ligne se référence elle-même. Une connexion MySQL avec une base n'affiche que cette base dans Databases.

Installer un projet (22/11/2026, `setup.rs`) : bouton « Installer un projet » de la page Projets. Source : dépôt Git (https, ssh ou git@, `git clone --`), archive ZIP (extraite sans sortir du dossier, dossier racine unique retiré, 2 Go au plus) ou dossier. Puis `.env` copié tel quel depuis `.env.example` / `.env.dist` (commentaires gardés), APP_KEY / APP_SECRET vides générés, base réglée sur un serveur local choisi (DATABASE_URL ou DB_*, ligne commentée réactivée, commentaire de fin gardé ; Symfony au `.env` versionné : `.env.local`), dépendances (composer / npm install), connexion Databases + `CREATE DATABASE`, migrations (`artisan migrate --force` ou `doctrine:migrations:migrate`), données de test en option. Diagnostic (Outils dev) : PHP, php.ini, extensions demandées par les projets (`ext-*`, `require.php`) et courantes, Composer, Node, Git (nom, e-mail), services et ports ; « Activer » une extension retire le `;` dans php.ini et phpForApache.ini (WAMP), copie `.ruche-bak` gardée.

Puis (22/11/2026) : « Envoyer ses mails ici » dans la carte Boîte mail de dev (Services) : `MAILER_DSN=smtp://localhost:1025` dans `.env.local` (Symfony) ou `MAIL_*` dans `.env` (Laravel ; MAIL_SCHEME / MAIL_ENCRYPTION seulement s'ils existent), serveur démarré au besoin. « Ménage du disque » (Outils dev) : `node_modules`, `vendor`, `var/cache`, `target`, `.next`, `.nuxt`, `.angular/cache` des projets reliés (fichier témoin requis : package.json, composer.json, Cargo.toml), tailles sans suivre les liens, cochés d'office si le projet n'a pas été lancé depuis 30 jours ; suppression refusée pendant que le projet tourne, confirmation en deux clics.

Puis (22/11/2026) : HTTPS des adresses `.test` / `.local` (`vhosts.rs`) : autorité locale de Ruche créée avec l'`openssl.exe` livré avec Apache (clé EC dans `certs` du dossier de données, contrainte de nom `test` et `local` : la clé ne peut signer aucun autre domaine), ajoutée aux autorités de l'utilisateur par `certutil -user -addstore Root` (confirmation Windows, pas d'admin ; empreinte notée pour la retirer), un certificat par adresse (825 jours), VirtualHost `*:443` seulement si le port 443 est libre ; « Désactiver » retire l'autorité et supprime `certs`. Importer un `.sql` (bouton dans Databases ou fichier déposé sur la fenêtre) : bases locales hors lecture seule, instantané pris avant, client `mysql` / `psql` (base cible en `--database`). Notes de cours : un clic sur un cours de l'agenda ouvre `Cours/<matière>/<AAAA-MM-JJ>.md` dans Notes (créée au besoin). Captures (fiche projet) : pages listées (une par ligne, depuis l'URL locale) capturées en page entière par le navigateur sans fenêtre (Edge, sinon Chrome, sinon Brave ; même recherche pour le mode soutenance), piloté par le protocole DevTools (port local choisi par le navigateur, client WebSocket minimal dans `presentation.rs`, hauteur limitée à 16 000 px), en 1440 px et 390 px (affichage mobile émulé), dans `docs/captures` du projet.

Supabase (22/11/2026, `supabase.rs`) : carte dans la fiche des projets Node.js. CLI par `npx --yes supabase` (celui du projet s'il est en devDependency) dans le dossier du projet, avec son Node.js ; Docker Desktop requis (tube `docker_engine`). Initialiser (`init`), Démarrer / Arrêter, aussi démarré en arrière-plan par « Lancer le projet » ; état lu par `status -o json` (API, Studio, Mailpit, port Postgres), jamais dans les logs. « Écrire dans le .env » : URL de l'API et clé anon seulement (`NEXT_PUBLIC_…` / `VITE_…` dans `.env.local`, sinon `SUPABASE_URL` / `SUPABASE_ANON_KEY`), jamais la clé service_role. Connexion Databases vers le Postgres local, liée au projet. « Réinitialiser la base » (`db reset`, confirmation, instantané avant si une connexion existe) et « Nouvelle migration » (nom vérifié). Logs dans `supabase:<projet>`.

Manques comblés (28/11/2026) : comptes Mail / Chat / Drive ajoutés, modifiés et supprimés dans l'interface (carte « Ajouter un compte », profils au choix, corbeille `account`) ; densité compacte / confortable (`data-density`, variables `--row-h`, `--section-gap`, `--page-x`, `--page-y`) ; ordre des sections de la barre latérale (`ui.sectionOrder`, Paramètres) ; glisser-déposer des favoris (vue Favoris sans recherche) ; service Redis (Laragon, ancien portage ou Memurai ; écoute sur 127.0.0.1, arrêt forcé) ; SQL Server dans Databases (`databases/mssql.rs`, chiffré, certificat auto-signé accepté seulement en local ou par SSH, lecture seule vérifiée par Ruche seulement) ; onglet « Schéma » dans l'explorateur (`databases/relations.rs`, tables par niveau, parentes à gauche) ; statut OneDrive par fichier (`drive.rs`) ; « Testeur d'API » dans Outils dev (`api.rs` : curl.exe de Windows, en-têtes et corps par fichiers temporaires, redirections non suivies ; historique de 30 et requêtes enregistrées par projet dans `store.json`, sans les valeurs des en-têtes sensibles ni les identifiants de l'adresse).

Redis et premier lancement (28/11/2026) : Redis aussi par WSL2 (`wsl.exe -e redis-server`, à installer dans la distribution, dossier de données en `/mnt/<lecteur>/…`) ou Docker Desktop (`docker run --rm --name ruche-redis`, image `redis:7-alpine`, port publié sur 127.0.0.1, conteneur resté d'une session interrompue retiré au démarrage), proposés comme versions du service ; arrêt propre de Redis par `SHUTDOWN` sur son port. Plus de « Noann » par défaut : au premier lancement (pas de `user` dans `store.json`), Ruche demande prénom et pseudo, pré-remplis avec le compte Windows.

Profils et adresses (28/11/2026) : Paramètres > Profils : créer, renommer, icône, couleur, supprimer (au moins un profil gardé). Un profil supprimé : comptes, espaces, catégories, projets et connexions qui n'étaient que dans ce profil passent dans le profil actif (ou le premier autre ; `profile_forget` pour `projects.json` et `databases.json`) ; ses favoris, son accueil et ses modules sont retirés. Bouton « Modifier » (crayon) dans la barre d'outils des pages web (espaces, Mail, Chat, Drive) ; adresse changée : la page ouverte est recréée.

Légèreté et clavier (28/11/2026) : pages des modules chargées à la première ouverture (`React.lazy` dans `registry.ts` ; ne pas importer un fichier de vue depuis ailleurs, sinon il revient dans le paquet principal). Site intégré caché depuis 1 min mis en pause (WebView2 `TrySuspend`, `suspend_web_space` ; Mail et Chat exclus pour leurs badges), reprise seule à l'affichage ; caché depuis `ui.webIdleMinutes` (60 par défaut, Paramètres > Système, 0 = jamais) : fermé, session gardée. Erreur d'affichage : `ErrorBoundary` (page en erreur seule, sinon toute l'app) et message dans `index.html` si un import plante avant le premier rendu ; erreurs notées dans `logs/interface.log` (`ui_error_log`, 1 Mo puis `interface.old.log`). Test de fumée `src/smoke.test.ts` : chaque page de module affichée par Vite SSR avec Tauri simulé (`src/test/tauri-mock.ts`). Éléments cliquables qui ne peuvent pas être des `<button>` : `pressable()` (`src/lib/pressable.ts`, Tab + Entrée / Espace).

Copier en local (Databases, `db_copy_to_local`) : bouton sur une connexion non modifiable (distante, lecture seule…) MySQL ou PostgreSQL ; dump complet de la base / du schéma ouvert, instantané de la cible locale du même moteur s'il y a quelque chose à écraser (sinon rien n'est écrit), exécution par le client `mysql` / `psql` ; MySQL : la base garde son nom ; le dump temporaire (`copy-tmp`) est toujours supprimé.

Déploiement (fiche projet, `deploy.rs`) : cible par projet dans `deploy.json` ; SFTP par `sftp.exe` d'OpenSSH en mode batch avec clé privée choisie (empreinte acceptée au premier envoi puis vérifiée, `deploy_known_hosts`), ou FTPS par `curl.exe` (`--ssl-reqd`, mot de passe dans le Gestionnaire d'identification `ruche/deploy/<projet>`, passé par un fichier de configuration temporaire supprimé). Fichiers du rendu (`deliverable_files`, jamais de `.env*`) plus `vendor/` en option ; seuls ceux changés depuis le dernier envoi réussi partent (manifeste `deploy/<projet>.json`, non mis à jour si l'envoi échoue) ; rien n'est supprimé sur le serveur. Hôte, utilisateur et dossier distant vérifiés (pas d'option, pas de `..`, pas de guillemets).

Synchronisation entre PC (Paramètres > Données, désactivée par défaut, `src/lib/sync.ts`) : chaque PC écrit son état dans `<OneDrive>\Ruche\sync\<nom du PC>.json` (toutes les 10 min) ; au démarrage, l'état des autres PC est fusionné avec celui-ci (fusion à trois avec le dernier état commun `sync-base.json`, `src/lib/merge.ts` : listes fusionnées par `id`, conflit = valeur de ce PC). Partagés : profils, comptes, espaces, catégories, accueil, agenda (événements et calendriers, `agenda.json` : un calendrier par adresse est téléchargé sur l'autre PC, un fichier .ics importé est à réimporter), offres, requêtes de l'API, `projects.json`, `databases.json`. Dossier d'un projet propre à un PC : « Choisir son dossier sur ce PC » (fiche projet, dossier introuvable) l'écrit dans `paths[<nom du PC>]` de projects.json, `path` garde le dossier partagé (`projects::localize` échange les deux au chargement et à l'enregistrement). Node.js de nvm-windows : dossier `root:` de son `settings.txt`, `NVM_HOME`, `%APPDATA%
vm`, `%LOCALAPPDATA%
vm`, et version active par `NVM_SYMLINK` (variables relues dans le registre si nvm est installé après le démarrage de Ruche). Jamais : mots de passe (Gestionnaire d'identification de chaque PC), apparence, chemins des services, favoris.

Améliorations (29/11/2026) : fenêtre « Nouveautés » au premier lancement d'une nouvelle version (notes de la release GitHub, `release_notes`, `ui.seenVersion`). Journal des erreurs de l'interface dans Paramètres > Système (`ui_error_read` / `ui_error_clear`). « Part de chacun » sur la fiche des projets Git à plusieurs auteurs (`project_contributors` : commits, lignes, fichiers par e-mail, sans fusions ni fichiers de verrouillage ; depuis le début, 30 j ou 7 j). « Consommation » dans Paramètres (`usage.rs` : mémoire et processeur de Ruche, de l'interface, des sites intégrés par dossier de session, des services et terminaux ; lignes de commande lues seulement pour reconnaître la session, jamais renvoyées ; boutons Fermer / Arrêter). Surveillance du site déployé : « Site en ligne » dans la cible de déploiement (`site_url`), vérifié toutes les 10 min (`deploy::watch`, adresse passée à PowerShell par variable d'environnement) ; notification si injoignable ou erreur 5xx, de retour, certificat HTTPS à 15 jours ou moins (une fois par jour). « Vérifier le site » (fiche projet, `project_site_check`) : parcourt les liens internes de l'URL locale depuis `/` avec le navigateur piloté des captures (30 pages au plus, jamais les liens de suppression, déconnexion, reset, `/admin/`) ; par page : code HTTP, temps, erreurs de la console (exceptions, `console.error`, ressources introuvables), images cassées, images sans `alt`, pages qui y mènent.

Puis (29/11/2026) : fenêtre des dumps (fiche des projets Symfony / Laravel, `dumps.rs`) : serveur de dumps de VarDumper du projet (`vendor`, sur 127.0.0.1:9912, lancé avec le PHP de Ruche), `dump_destination` décommenté dans `config/packages/debug.yaml` (Symfony) ou `VAR_DUMPER_FORMAT=server` dans `.env` (Laravel) ; 200 dumps gardés, fichier et ligne cliquables. Requêtes SQL du projet en cours (`sqllog.rs`, base liée MySQL / MariaDB locale hors lecture seule) : journal lent du serveur avec `long_query_time=0` dans `sqllog` du dossier de données, réglages d'origine remis à l'arrêt (et à la fermeture de Ruche), arrêt seul au-delà de 200 Mo ; requêtes par connexion avec durée et lignes, requête de même forme répétée 5 fois ou plus dans une connexion signalée (N+1). Lien avec les assistants de code (`agent.rs`) : `ruche.exe agent <commande>` (projects, project, services, errors, dumps, queries, mails ; JSON, projet du dossier courant par défaut), compétence `SKILL.md` installée dans `~/.claude/skills/ruche` et `~/.agents/skills/ruche` (Paramètres > Assistants de code) et serveur MCP `ruche.exe mcp` (stdio, mêmes outils en lecture seule) ; lus directement dans le dossier de données, jamais de mot de passe ni de valeur de `.env` (noms des variables seulement). Git dans la fiche projet (`gitops.rs`, `GitTools.tsx`) : conflits (opération détectée, choix par bloc « ta version / version reçue / les deux », Terminer / Annuler sans éditeur), « Pull (fusion) » quand les branches divergent, remise de côté (stash avec fichiers nouveaux, reprendre / appliquer / supprimer en deux clics), historique (diff d'un commit, annuler un commit par `git revert`, remettre un fichier comme après un commit). Nouveau projet depuis un modèle (fenêtre « Installer un projet », `project_create`) : Symfony webapp, Laravel (composer create-project), React ou Vue (Vite + TypeScript), PHP simple ; puis .env, base, migrations, adresse `nom.test` (vers le port 5173 pour Vite) et premier commit (`project_git_init`). `ruche.json` à la racine du dépôt (services par type, PHP `8.3`, Node `20`, adresse, nom de base ; jamais de chemin ni de secret) : appliqué à l'installation, écrit par « Écrire ruche.json » (carte Configuration). Adresse `.test` vers le serveur d'un projet Node (« Vers le port », `proxy_port`) : `ProxyPass` d'Apache vers 127.0.0.1:port avec websockets (`upgrade=websocket`, Apache 2.4.47+), Host d'origine non transmis, HTTPS de l'autorité locale compris. Outils dev « JSON, YAML, CSV » (JSON vers YAML, JSON et CSV dans les deux sens, séparateur `;` par défaut) et « Comparer deux textes » (diff ligne à ligne), dans `src/modules/tools/text.ts`.

Puis (29/11/2026, suite) : routes Symfony / Laravel (`routes.rs` : `debug:router` / `route:list` en JSON, carte de la fiche projet et Ctrl+K ; contrôleur ouvert à la ligne d'après l'autoload PSR-4, sinon l'adresse GET sans paramètre). Spring Boot et Node.js : routes lues dans le code (`routes_src.rs`, sans lancer le projet) : `@GetMapping`… avec le `@RequestMapping` de la classe, décorateurs NestJS, `router.get('/…')` d'Express / Fastify (préfixes `app.use('/api', routeur)` suivis par `require` / `import`), fichiers `app/` et `pages/` de Next.js ; carte masquée si aucune route (projet sans serveur web). Lancement Spring Boot (fiche projet, « Lancement ») : `mvnw.cmd` / `gradlew.bat` du projet par leur chemin complet, sinon `mvn` / `gradle` du PATH, `spring-boot:run -B` ou `bootRun --console=plain` (arguments fixes), logs comme `npm run`, JDK choisi dans la fiche (`java.rs` : JDK des dossiers des distributions et de `~/.jdks`, javac requis), sinon celui de la version demandée par pom.xml / Gradle, sinon `JAVA_HOME` de Windows ; passé en `JAVA_HOME` et en tête du PATH (lancement, terminaux) ; URL `http://localhost:<server.port>` (application.properties / .yml, 8080 par défaut), attente du port 90 s. Lignes Node.js / PHP / Java de la fiche affichées seulement si le projet s'en sert. Front et back dans des sous-dossiers (`client/`, `server/`) : scripts `client/dev`, `server/spring-boot:run` lancés dans leur dossier (principal + « En plus »), type d'après le back (l'interface : JavaFX, Electron, front web, seulement à défaut), back en lancement principal et interface en plus, dépendances vérifiées par sous-dossier lancé (`client/npm`). Interface JavaFX (`javafx-maven-plugin` : `javafx:run`, `org.openjfx.javafxplugin` : tâche Gradle `run`) lancée par Maven / Gradle comme Spring Boot. URL par défaut (ajout du projet, ou lancements changés sans URL) : port du front lancé (Vite et son `vite.config`, Next, Angular, `--port` des scripts), sinon du back (`server.port`, `PORT || 5000`, `.listen(3000`) ; JavaFX et Electron n'en ont pas. Version de Node.js lue dans le dossier du premier script npm lancé ; Vitest / PHPUnit cherchés aussi dans les sous-dossiers (`client/vitest`) ; routes Java et Node lues ensemble. Webhooks reçus (carte dans Services, `webhooks.rs`) : serveur sur 127.0.0.1:8890 seulement, 100 requêtes gardées en mémoire seulement (jamais sur le disque), réponse 200, partage sur Internet par le tunnel, rejeu vers l'adresse du projet par le testeur d'API. `.env` incomplet au lancement (`project_env_missing` / `project_env_complete`, `setup.rs`) : noms des variables du modèle absentes du `.env` + `.env.local` (jamais les valeurs), ajoutées avec la valeur du modèle dans `.env` (`.env.local` pour Symfony). Tests du projet (`testrun.rs`, carte Tests) : PHPUnit (`--log-teamcity`) ou Vitest (`--reporter=json`), avec le PHP / Node.js du projet ; échec ouvert à la ligne, « Relancer les échecs » (filtre exact) ; après un pull, relancés seulement si déjà lancés depuis Ruche (échecs gardés dans le localStorage), notification des tests qui passaient avant. Recherche dans le code (Ctrl+K, `codesearch.rs`) : fichiers du rendu des projets du profil, sans `vendor`, `node_modules`, verrous, minifiés, `.env*` ni binaires, 512 Ko par fichier, 30 résultats. PATH Windows (Outils dev, `winpath.rs`) : PATH système (lecture seule) et utilisateur lus dans le registre sans remplacer les `%…%`, introuvables, doublons, programmes présents dans plusieurs dossiers (le premier gagne) ; le PATH utilisateur se réordonne ou se nettoie seulement (aucune entrée ajoutée), écrit en REG_EXPAND_SZ avec WM_SETTINGCHANGE, sauvegarde avant dans `path-backups` (10 gardées), « Annuler la dernière modification ».

Mises à jour (étape 7, faite le 20/11/2026) : Ruche lit la release par l'API GitHub sans compte (`github::public_get`, dépôt public) et télécharge les fichiers par leurs liens publics (`browser_download_url`). `src-tauri/src/updater.rs` lit la dernière release, télécharge l'installeur et son `.sig`, vérifie la signature (minisign, clé publique dans le code) puis lance l'installeur en mode passif (`/P /UPDATE /R`). Vérification au démarrage (notification) et bouton dans Paramètres > Système. Clé privée : `%USERPROFILE%\.tauri\ruche.key` (hors dépôt, sans mot de passe, à sauvegarder : sans elle, plus aucune mise à jour possible). Pour publier : monter la version (package.json, Cargo.toml, tauri.conf.json), `npm run tauri build`, signer l'installeur avec `npx tauri signer sign -f <clé privée> -p "" <installeur>` (crée le `.sig`), tag `vX.Y.Z`, copier `Ruche_X.Y.Z_x64-setup.exe` et son `.sig` dans `release/` à la racine (dossier des installeurs, ignoré par Git), puis les joindre à la release GitHub depuis ce dossier. La 0.2.0 utilisait encore le plugin updater (adresse publique) : elle se met à jour à la main.

Signature Authenticode (18/12/2026) : le Contrôle intelligent des applications de Windows bloque un exe non signé sans réputation. Signature gratuite par SignPath Foundation : dépôt public, licence MIT (`LICENSE`), `CODE_SIGNING_POLICY.md` (mention imposée « Free code signing provided by SignPath.io, certificate by SignPath Foundation »), build par GitHub Actions seulement (`.github/workflows/release.yml`, au tag `vX.Y.Z`) : `tauri build --no-bundle`, `ruche.exe` signé par SignPath, `tauri bundle --bundles nsis` avec cet exe, installeur signé par SignPath, `.sig` minisign ajouté ensuite (secret `TAURI_SIGNING_PRIVATE_KEY`), release en brouillon. Le désinstalleur NSIS (créé dans l'installeur) n'est pas signé. Tant que SignPath n'a pas accepté le projet, publier à la main comme ci-dessus.

---

## 11. Fonctionnalités futures

> Ces fonctionnalités sont **validées sur le principe mais pas prioritaires** : l'utilisateur n'en a pas besoin tout de suite.
> **Ne pas les implémenter avant que l'utilisateur le demande.**
> L'architecture (modules 6.0, profils 6.15, notifications 6.16, blocs de l'accueil 6.1) doit permettre de les ajouter **sans refonte**.
> Les éléments marqués *(à voir)* ne sont pas encore décidés.

### 11.1 Système et confort

- **Raccourci global** (ex. `Alt+Espace`) qui ouvre la recherche Ctrl+K même quand l'app est en arrière-plan (`tauri-plugin-global-shortcut`).
- **Icône dans la zone de notification** (près de l'horloge) : menu rapide avec les favoris, les services (démarrer/arrêter) et l'ouverture de l'app.
- **Sauvegarde de la configuration sur le Drive** : export JSON (sans les secrets) dans le dossier OneDrive, restauration en un clic.

### 11.2 École et alternance

- **Agenda école + entreprise** :
  - import de l'emploi du temps par URL ou fichier `.ics` (ex. calendrier Outlook de l'école publié en ICS) ;
  - vue semaine et mois, en distinguant les jours école et les jours entreprise ;
  - les rappels passent par le centre de notifications (6.16) ;
  - fournit un bloc « Prochains cours » pour l'accueil.
  - Source de l'emploi du temps Ynov : export iCal personnel d'HyperPlanning (`hp26.ynov.com`, lien avec clé `icalsecurise`, ajouté par URL dans l'agenda).

### 11.3 Développement

- **Terminal intégré** : onglets, ouverture dans le dossier d'un projet (`xterm.js` côté interface, `portable-pty` côté Rust). PowerShell par défaut.
- **Conteneurs Docker** : liste des conteneurs, démarrer / arrêter / redémarrer, logs. Utilise l'API de Docker Desktop (crate `bollard`). Un projet peut déclarer ses conteneurs.
- **Version de PHP par projet** : plusieurs installations de PHP déclarées dans les paramètres, version choisie dans la fiche projet et utilisée au lancement.
- **Adresses locales `mon-projet.test`** : création d'un virtual host Apache et d'une entrée dans le fichier `hosts`.
  - Modifier `hosts` demande les **droits administrateur**. Passer par une élévation ponctuelle (UAC) pour cette seule opération, jamais lancer toute l'app en admin.
  - Toujours sauvegarder `hosts` avant de le modifier.
- **Ports utilisés** : liste de qui écoute sur quel port (PID, programme). Bouton pour arrêter le processus, avec confirmation.
- **GitHub** :
  - dépôts, pull requests, issues et notifications ;
  - connexion par OAuth (device flow) ;
  - jeton dans le Gestionnaire d'identification Windows.
- **Éditeur de fichiers `.env`** par projet :
  - valeurs sensibles masquées par défaut (clés contenant `PASSWORD`, `SECRET`, `KEY`, `TOKEN`) ;
  - jamais de valeurs `.env` dans les logs ni dans la sauvegarde.
- **MCD / MLD** : l'utilisateur a déjà un projet séparé qui recrée WinDesign.
  - **Intégré** : module « MCD / MLD » (section Développement), livré avec Ruche (`src-tauri/mcd`, ressource de l'installeur ; mise à jour par `npm run mcd:sync` : tests, build, `dist/` et serveur en un fichier `server.mjs`). Avec Node.js : `server.mjs` sur 127.0.0.1:8787 (app et partage, salles dans `mcd` du dossier de données) ; sans Node.js : fichiers servis par Ruche sur le même port, sans partage. Affiché dans une webview `web/mcd`, sans accès aux commandes.
  - Projet : `A:\Prog\Outils\WinDesign\app` (« Merise Studio », Vite + React).
  - Commande : `npm run dev`, adresse `http://localhost:5173`. Le partage demande en plus `npm run server` (port 8787).
- **Mini testeur d'API** *(fait, Outils dev)* : requêtes HTTP (méthode, en-têtes, corps JSON), historique, collections par projet.

### 11.4 Idées non retenues pour l'instant

Tâches / Kanban, journal d'alternance, Pomodoro et suivi du temps, veille RSS, bibliothèque de snippets.


---

## 12. Conventions pour Claude Code

- Textes de l'interface **en français**. Code (variables, fonctions, fichiers) **en anglais**.
- Lancer et tester **uniquement avec `npm run tauri dev`**.
- Respecter la maquette `docs/maquette.html` pour le style : couleurs, tailles, espacements. Pour la liste des modules, la section 5 fait foi.
- Ne pas ajouter de dépendance sans raison. Rester léger.
- Ne pas implémenter les points marqués « à définir » ni les fonctionnalités de la section 11 avant que l'utilisateur les demande.
- Une étape du plan (section 10) à la fois, en vérifiant que l'app se lance avant de passer à la suite.
