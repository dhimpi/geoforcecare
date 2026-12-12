/**
 * Persistent SIMULASI marker. CLAUDE.md §10.2 requires every simulation screen
 * to stay visibly marked so demo data is never mistaken for LIVE data.
 */
export default function ModeWatermark() {
    return (
        <div aria-hidden="true" className="pointer-events-none fixed bottom-4 right-4 z-40">
            <span className="rounded-full border border-amber-300/80 bg-amber-50/95 px-4 py-1 text-[10px] font-extrabold uppercase tracking-[0.3em] text-amber-800 shadow-sm">
                Simulasi
            </span>
        </div>
    );
}
