const styles = {
  red: "bg-red text-white font-bold",
  yellow: "bg-yellow text-[#1a1405] font-bold",
  grey: "text-text-3 font-medium",
};

export default function Badge({ kind, children }: { kind: keyof typeof styles; children: React.ReactNode }) {
  return (
    <span className={`min-w-[22px] h-[22px] px-[7px] rounded-[11px] text-[12px] grid place-items-center ${styles[kind]}`}>
      {children}
    </span>
  );
}
