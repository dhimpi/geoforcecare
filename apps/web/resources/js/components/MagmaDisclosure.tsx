type Props = {
    source: string;
    publishedAt?: string | null;
    fetchedAt?: string | null;
    stale?: boolean;
};

/**
 * Attribution required whenever MAGMA data is shown: source, publication time,
 * fetch time, a staleness marker, and the official-channel disclaimer.
 */
export default function MagmaDisclosure({ source, publishedAt, fetchedAt, stale = false }: Props) {
    return (
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5" aria-labelledby="magma-source">
            <div className="flex flex-wrap items-start justify-between gap-2">
                <div>
                    <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">Sumber data</p>
                    <h2 className="mt-1.5 text-sm font-bold text-slate-800" id="magma-source">
                        Atribusi &amp; validitas
                    </h2>
                </div>
                {stale && (
                    <span className="rounded-full bg-amber-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                        Mungkin tidak terkini
                    </span>
                )}
            </div>

            <dl className="mt-4 space-y-2.5 text-[11px]">
                <div className="flex items-start justify-between gap-4">
                    <dt className="text-slate-400">Sumber</dt>
                    <dd className="text-right font-semibold text-slate-700">{source}</dd>
                </div>
                <div className="flex items-start justify-between gap-4">
                    <dt className="text-slate-400">Waktu terbit</dt>
                    <dd className="text-right font-semibold text-slate-700">{publishedAt ?? 'Belum tersedia'}</dd>
                </div>
                <div className="flex items-start justify-between gap-4">
                    <dt className="text-slate-400">Waktu diambil</dt>
                    <dd className="text-right font-semibold text-slate-700">{fetchedAt ?? 'Belum tersedia'}</dd>
                </div>
            </dl>

            <p className="mt-4 rounded-xl bg-slate-50 p-3 text-[10px] leading-4 text-slate-500">
                Bukan kanal peringatan resmi PVMBG. Selalu rujuk informasi dan rekomendasi resmi dari MAGMA Indonesia,
                PVMBG.
            </p>
        </section>
    );
}
