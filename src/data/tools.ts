// Catalogue de la boîte à outils (CLAUDE.md §6.5)
export interface Tool {
  name: string;
  category: string;
  description: string;
  studentFree: boolean;
  url: string;
  /** Identifiant winget (doit aussi être dans PACKAGES de src-tauri/src/tools.rs). */
  winget?: string;
  /** Page de demande de l'offre étudiante, quand il faut la demander. */
  offer?: string;
}

export const tools: Tool[] = [
  { name: "Notion", category: "Organisation", description: "Notes, wiki perso, suivi des cours et de l'alternance.", studentFree: true, url: "https://notion.so", winget: "Notion.Notion", offer: "https://www.notion.so/product/notion-for-education" },
  { name: "Obsidian", category: "Organisation", description: "Notes Markdown locales avec liens entre elles.", studentFree: true, url: "https://obsidian.md", winget: "Obsidian.Obsidian" },
  { name: "Todoist", category: "Organisation", description: "Gestion des tâches et des deadlines.", studentFree: false, url: "https://todoist.com", winget: "Doist.Todoist" },
  { name: "VS Code", category: "Développement", description: "Éditeur polyvalent avec beaucoup d'extensions.", studentFree: true, url: "https://code.visualstudio.com", winget: "Microsoft.VisualStudioCode" },
  { name: "JetBrains", category: "Développement", description: "IntelliJ, PhpStorm, WebStorm, DataGrip.", studentFree: true, url: "https://jetbrains.com/student", winget: "JetBrains.Toolbox", offer: "https://www.jetbrains.com/shop/eform/students" },
  { name: "GitHub", category: "Développement", description: "Versionner ton code + Student Developer Pack.", studentFree: true, url: "https://education.github.com/pack", winget: "Git.Git", offer: "https://education.github.com/pack" },
  { name: "Docker", category: "Développement", description: "Environnements reproductibles.", studentFree: true, url: "https://docker.com", winget: "Docker.DockerDesktop" },
  { name: "Postman", category: "Développement", description: "Tester des API.", studentFree: true, url: "https://postman.com", winget: "Postman.Postman" },
  { name: "DBeaver", category: "Développement", description: "Client SQL universel.", studentFree: true, url: "https://dbeaver.io", winget: "DBeaver.DBeaver.Community" },
  { name: "Figma", category: "Conception", description: "Maquettes UI, gratuit pour les étudiants.", studentFree: true, url: "https://figma.com", winget: "Figma.Figma", offer: "https://www.figma.com/education/" },
  { name: "draw.io", category: "Conception", description: "Schémas UML, MCD, architecture.", studentFree: true, url: "https://draw.io", winget: "JGraph.Draw" },
  { name: "Anki", category: "Apprentissage", description: "Flashcards à répétition espacée.", studentFree: true, url: "https://apps.ankiweb.net", winget: "Anki.Anki" },
  { name: "Bitwarden", category: "Utilitaires", description: "Gestionnaire de mots de passe.", studentFree: true, url: "https://bitwarden.com", winget: "Bitwarden.Bitwarden" },
];
