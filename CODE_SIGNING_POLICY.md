# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## Ce qui est signé

- `ruche.exe` et l'installeur `Ruche_X.Y.Z_x64-setup.exe` de chaque [release](https://github.com/ChineseEatCat/Ruche/releases).
- Ils sont construits par GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)) depuis ce dépôt public, au tag `vX.Y.Z`. Rien n'est construit ni signé sur un PC.
- Seul le code de ce dépôt est signé. Les programmes que Ruche lance (Apache, PHP, MySQL, Node.js…) appartiennent à leurs éditeurs et ne sont pas signés par ce projet.

## Rôles

| Rôle | Personne |
|---|---|
| Auteur et relecteur | [Noann (@ChineseEatCat)](https://github.com/ChineseEatCat) |
| Approbateur des signatures | [Noann (@ChineseEatCat)](https://github.com/ChineseEatCat) |

Chaque demande de signature est approuvée à la main dans SignPath. Les comptes GitHub et SignPath des membres utilisent l'authentification à deux facteurs.

## Confidentialité

Ruche ne transfère aucune information vers d'autres systèmes, sauf à la demande de l'utilisateur ou de la personne qui l'installe ou l'utilise :

- vérification des mises à jour et notes de version sur l'API GitHub de ce dépôt ;
- sites, comptes et services que l'utilisateur ajoute lui-même (mail, chat, agenda, GitHub, bases de données, déploiement, partage sur Internet…) ;
- synchronisation entre PC, seulement si l'utilisateur l'active, dans son propre dossier OneDrive.

Aucune télémétrie. Mots de passe et jetons restent dans le Gestionnaire d'identification Windows de chaque PC.
