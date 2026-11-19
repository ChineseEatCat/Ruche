import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type UserFileKind = "logo" | "avatar" | "font";

/** Enregistre un fichier choisi par l'utilisateur ; retourne son chemin relatif (identity/logo.png). */
export async function saveUserFile(kind: UserFileKind, file: File): Promise<string> {
  const ext = file.name.split(".").pop()?.toLowerCase() ?? "";
  const data = new Uint8Array(await file.arrayBuffer());
  return invoke<string>("save_user_file", data, { headers: { kind, ext } });
}

export const readUserFile = (path: string) => invoke<ArrayBuffer>("read_user_file", { path });

export const deleteUserFile = (kind: UserFileKind) => invoke("delete_user_file", { kind });

const MIME: Record<string, string> = { svg: "image/svg+xml", jpg: "image/jpeg" };

/** URL affichable d'une image enregistrée (null tant qu'elle charge ou si absente). */
export function useUserImage(path: string | null) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!path) return setUrl(null);
    let objectUrl: string | undefined;
    const ext = path.split(".").pop()!;
    readUserFile(path)
      .then((buf) => {
        objectUrl = URL.createObjectURL(new Blob([buf], { type: MIME[ext] ?? `image/${ext}` }));
        setUrl(objectUrl);
      })
      .catch(() => setUrl(null));
    return () => {
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [path]);
  return url;
}
