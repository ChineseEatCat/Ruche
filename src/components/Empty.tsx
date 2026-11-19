/** État vide d'un bloc. */
export default function Empty({ children, action }: { children: React.ReactNode; action?: { label: string; run: () => void } }) {
  return (
    <div className="h-full min-h-[72px] flex flex-col items-start justify-center gap-2 text-text-3">
      <p>{children}</p>
      {action && (
        <button onClick={action.run} className="text-accent font-medium hover:underline">
          {action.label}
        </button>
      )}
    </div>
  );
}
