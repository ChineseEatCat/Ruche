// Catalogue de la boîte à outils (CLAUDE.md §6.5)
export interface Tool {
  name: string;
  category: string;
  description: string;
  studentFree: boolean;
  url: string;
}

export const tools: Tool[] = [
  { name: "Notion", category: "Organisation", description: "Notes, wiki perso, suivi des cours et de l'alternance.", studentFree: true, url: "https://notion.so" },
  { name: "Obsidian", category: "Organisation", description: "Notes Markdown locales avec liens entre elles.", studentFree: true, url: "https://obsidian.md" },
  { name: "Todoist", category: "Organisation", description: "Gestion des tâches et des deadlines.", studentFree: false, url: "https://todoist.com" },
  { name: "VS Code", category: "Développement", description: "Éditeur polyvalent avec beaucoup d'extensions.", studentFree: true, url: "https://code.visualstudio.com" },
  { name: "JetBrains", category: "Développement", description: "IntelliJ, PhpStorm, WebStorm, DataGrip.", studentFree: true, url: "https://jetbrains.com/student" },
  { name: "GitHub", category: "Développement", description: "Versionner ton code + Student Developer Pack.", studentFree: true, url: "https://education.github.com/pack" },
  { name: "Docker", category: "Développement", description: "Environnements reproductibles.", studentFree: true, url: "https://docker.com" },
  { name: "Postman", category: "Développement", description: "Tester des API.", studentFree: true, url: "https://postman.com" },
  { name: "DBeaver", category: "Développement", description: "Client SQL universel.", studentFree: true, url: "https://dbeaver.io" },
  { name: "Figma", category: "Conception", description: "Maquettes UI, gratuit pour les étudiants.", studentFree: true, url: "https://figma.com" },
  { name: "draw.io", category: "Conception", description: "Schémas UML, MCD, architecture.", studentFree: true, url: "https://draw.io" },
  { name: "Anki", category: "Apprentissage", description: "Flashcards à répétition espacée.", studentFree: true, url: "https://apps.ankiweb.net" },
  { name: "Bitwarden", category: "Utilitaires", description: "Gestionnaire de mots de passe.", studentFree: true, url: "https://bitwarden.com" },
];
