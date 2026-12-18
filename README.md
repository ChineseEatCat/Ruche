# Ruche

Application de bureau Windows qui regroupe au même endroit tout ce dont un étudiant en informatique a besoin : mails, chat, drive, notes, sites de l'école, logiciels favoris et tout un environnement de développement local.

Faite avec **Tauri 2** (Rust + WebView2) et **React + TypeScript** : légère (installeur d'environ 5 Mo), rapide et peu gourmande en mémoire.

![Accueil](docs/captures/accueil.png)

| Projets | Databases |
|---|---|
| ![Fiche projet](docs/captures/projets.png) | ![Explorateur de base](docs/captures/databases.png) |
| **Services** | **Agenda** |
| ![Services](docs/captures/services.png) | ![Agenda](docs/captures/agenda.png) |

*Captures faites avec des données de démo : `npx vite --config docs/demo/vite.config.ts`, puis `http://localhost:1430/?view=projects&sub=boutique` (interface seule, Tauri simulé).*

## Fonctionnalités

**Au quotidien**
- **Accueil en blocs** déplaçables et redimensionnables (favoris, mails non lus, services, projets récents, cours du jour, notifications).
- **Mail, Chat, Drive** : Outlook, Gmail, Discord, Teams, Google Drive… affichés *dans* l'application (webviews natives, session conservée, badges de non-lus). **OneDrive** en explorateur natif avec le statut de synchronisation de chaque fichier.
- **Espaces web** rangés en catégories, avec leurs sous-sites.
- **Agenda** école / entreprise (import ICS), rappels, rendus liés aux projets.
- **Notes** Markdown locales, compatibles Obsidian.
- **Applications favorites** détectées depuis le menu Démarrer, lancées en un clic.
- **Profils** École / Entreprise / Perso, **centre de notifications** commun, recherche globale `Ctrl+K`.

**Développement**
- **Services** sans XAMPP ni Laragon ouverts : Apache, PHP, MySQL / MariaDB, PostgreSQL, MongoDB, Redis ; logs en direct, conflits de port, adresses `.test` en HTTPS.
- **Projets** : détection du type, infos Git, « Lancer le projet » (services, éditeur, adresse), installation depuis un dépôt ou une archive, préparation et zip du rendu, mode soutenance, déploiement SFTP / FTPS, partage sur Internet.
- **Databases** : MySQL, PostgreSQL, SQLite, SQL Server ; explorateur, éditeur SQL, schéma relationnel, instantanés, données de test, import / export, copie d'une base distante en local.
- **Outils dev** : terminal intégré, Docker, GitHub, ports utilisés, éditeur `.env`, testeur d'API, boîte mail de dev (SMTP local), diagnostic PHP, ménage du disque, couleurs et contraste, QR code.
- **Boîte à outils** : catalogue de logiciels utiles, installés et mis à jour avec winget.

**Confort**
- Thèmes, couleur d'accent, police, densité, logo et avatar.
- Modules activables un par un, sections réordonnables.
- Synchronisation entre PC par OneDrive (sans les mots de passe), sauvegarde de la configuration, corbeille 30 jours, verrouillage des sections sensibles.
- Mises à jour automatiques signées.

## Installation

Télécharger `Ruche_X.Y.Z_x64-setup.exe` dans les [releases](https://github.com/ChineseEatCat/Ruche/releases), puis le lancer. L'installation se fait pour l'utilisateur courant, sans droits administrateur.

Configuration requise : Windows 10 ou 11 (WebView2, déjà présent sur Windows 11).

## Développement

Prérequis : [Rust](https://rustup.rs), Node.js 20+, et les [prérequis Tauri pour Windows](https://tauri.app/start/prerequisites/).

```powershell
npm install
npm run tauri dev
```

Vérifications :

```powershell
npx tsc --noEmit
npm test
cd src-tauri; cargo test
```

`npm test` affiche aussi chaque page de module dans Vite (Tauri simulé) : une page qui plante au rendu fait échouer le test.

### Structure

```
src/                  interface React
  modules/            un dossier par module, déclaré dans modules/registry.ts
  components/         barre latérale, barre de titre, recherche…
  lib/                store, wrappers des commandes Rust, utilitaires
src-tauri/src/        commandes Rust (un fichier par domaine)
docs/                 maquette de référence et captures
CLAUDE.md             cahier des charges complet
```

Ajouter un module = un dossier dans `src/modules/` et une entrée dans `registry.ts` (vue chargée à la demande, section de la barre latérale, blocs de l'accueil).

### Publier une version

1. Monter la version dans `package.json`, `src-tauri/Cargo.toml` et `src-tauri/tauri.conf.json`.
2. Pousser le tag `vX.Y.Z` : [`.github/workflows/release.yml`](.github/workflows/release.yml) compile Ruche, fait signer `ruche.exe` puis l'installeur par SignPath (approbation dans SignPath), ajoute le `.sig` des mises à jour et crée la release en brouillon.
3. Écrire les notes de la release, puis « Publish release ».

La clé privée des mises à jour (`TAURI_SIGNING_PRIVATE_KEY`, secret du dépôt) n'est jamais dans le code : sans elle, plus aucune mise à jour automatique n'est possible.

## Signature du code

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org). Voir la [politique de signature](CODE_SIGNING_POLICY.md).

## Sécurité

- Les sites intégrés n'ont accès à **aucune** commande Tauri : les permissions ne visent que la fenêtre principale.
- Ruche n'exécute que des programmes déjà enregistrés (scan, sélecteur de fichier, paramètres), jamais une commande venue de l'interface.
- Mots de passe, jetons et clés vont dans le **Gestionnaire d'identification Windows**, jamais dans `store.json`, les logs, les sauvegardes ni la synchronisation.
- Bases distantes en lecture seule par défaut, confirmation avant toute requête destructive.
- Mises à jour vérifiées par signature avant d'être installées.

## Licence

[MIT](LICENSE)
