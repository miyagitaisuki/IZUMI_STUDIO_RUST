export const Bad = () => { const a = window.open; const b = globalThis["eval"]; return <div>{String(a)}{String(b)}</div>; };
