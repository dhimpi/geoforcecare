import EmptyState from '@/components/EmptyState';
import MagmaDisclosure from '@/components/MagmaDisclosure';
import VolcanoMap, { type VolcanoPoint } from '@/components/VolcanoMap';
import AppLayout from '@/layouts/AppLayout';
import type { CapFeed, Mode, VenAlert, VolcanoSummary } from '@/types';

type Props = {
    mode: Mode;
    source: string;
    fetchedAt: number | null;
    stale: boolean;
    statusNote: string | null;
    volcanoes: VolcanoSummary[];
    cap: CapFeed | null;
    capError: string | null;
    ven: VenAlert | null;
    venError: string | null;
};

const RULES = [
    {
        title: 'Apa adanya',
        body: 'Teks status, rekomendasi, dan judul kejadian ditampilkan persis seperti yang diterbitkan MAGMA. GFC tidak mengubah, menafsirkan ulang, atau memprakirakan status gunung api.',
    },
    {
        title: 'Waktu ikut tampil',
        body: 'Setiap nilai membawa waktu terbit dari PVMBG dan waktu pengambilan oleh GFC, sehingga pembaca tahu seberapa segar datanya.',
    },
    {
        title: 'Cache ditandai',
        body: 'Data yang melewati batas cache diberi lencana "mungkin tidak terkini" dan tidak pernah disajikan seolah real-time.',
    },
];

export default function LiveIndex({
    mode,
    source,
    fetchedAt,
    stale,
    statusNote,
    volcanoes,
    cap,
    capError,
    ven,
    venError,
}: Props) {
    const points: VolcanoPoint[] = volcanoes.flatMap((volcano) => {
        if (volcano.latitude === null || volcano.longitude === null) return [];
        return [
            {
                code: volcano.code ?? '',
                name: volcano.name,
                latitude: volcano.latitude,
                longitude: volcano.longitude,
                levelRank: volcano.levelRank,
                levelText: volcano.levelText ?? 'Tingkat belum tersedia',
            },
        ];
    });

    const fetchedAtLabel = formatUnixWib(fetchedAt);

    return (
        <AppLayout
            description="Status gunung api dari MAGMA Indonesia, PVMBG. Ditampilkan apa adanya, lengkap dengan waktu terbit dan waktu pengambilan."
            mode={mode}
            title="Live"
        >
            <div className="space-y-4">
                <section className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white">
                    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-100 px-5 py-4">
                        <div>
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                Sebaran gunung api
                            </p>
                            <h2 className="mt-1 text-sm font-bold text-slate-800">Peta pemantauan nasional</h2>
                        </div>
                        <div className="flex items-center gap-2">
                            <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                {volcanoes.length > 0 ? `${volcanoes.length} gunung api` : 'Status belum tersedia'}
                            </span>
                            {ven !== null && (
                                <span className="rounded-full bg-orange-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-orange-800 ring-1 ring-orange-200">
                                    Zona resmi CAP
                                </span>
                            )}
                            {stale && (
                                <span className="rounded-full bg-amber-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                                    Mungkin tidak terkini
                                </span>
                            )}
                        </div>
                    </div>

                    <VolcanoMap className="h-[520px]" volcanoes={points} zones={ven?.zones ?? null} />

                    <p className="border-t border-slate-100 px-5 py-3 text-[10px] leading-4 text-slate-400">
                        Peta dasar: OpenStreetMap (ODbL) melalui arsip PMTiles yang di-host sendiri. Penanda hanya
                        digambar dari koordinat dan tingkat resmi MAGMA; tidak ada gunung contoh. Citra satelit
                        proprietary tidak dipakai karena aturan komponen lomba.
                    </p>
                </section>

                <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_320px]">
                    <div className="space-y-4">
                        <VenPanel error={venError} ven={ven} />

                        <CapPanel cap={cap} error={capError} />

                        {volcanoes.length > 0 ? (
                            volcanoes.map((volcano) => (
                                <VolcanoCard key={volcano.code ?? volcano.name} volcano={volcano} />
                            ))
                        ) : (
                            <EmptyState
                                badge="Status resmi"
                                description={
                                    statusNote ??
                                    'Backend belum menerima data status dari MAGMA. Halaman ini tidak menampilkan status contoh, perkiraan, atau interpretasi apa pun.'
                                }
                                icon="live"
                                title="Status tingkat aktivitas belum tersedia"
                            />
                        )}
                    </div>

                    <aside className="space-y-4">
                        <MagmaDisclosure fetchedAt={fetchedAtLabel} source={source} stale={stale} />

                        <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                Aturan penyajian
                            </p>
                            <ul className="mt-3 space-y-4">
                                {RULES.map((rule) => (
                                    <li key={rule.title}>
                                        <p className="text-[11px] font-bold text-slate-700">{rule.title}</p>
                                        <p className="mt-1 text-[10px] leading-4 text-slate-500">{rule.body}</p>
                                    </li>
                                ))}
                            </ul>
                        </section>
                    </aside>
                </div>
            </div>
        </AppLayout>
    );
}

function VenPanel({ ven, error }: { ven: VenAlert | null; error: string | null }) {
    if (error !== null) {
        return (
            <section className="rounded-2xl border border-rose-200 bg-rose-50/60 p-5">
                <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-rose-700">CAP VEN</p>
                <p className="mt-2 text-[10px] leading-4 text-rose-900">
                    Dokumen letusan terbaru tidak bisa diambil: {error}
                </p>
            </section>
        );
    }
    if (ven === null) return null;

    const polygonCount = ven.areas.reduce((total, area) => total + area.polygons, 0);

    return (
        <section className="rounded-2xl border border-orange-200/70 bg-white">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-orange-100 px-5 py-4">
                <div>
                    <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-orange-700">
                        Letusan terbaru · CAP VEN
                    </p>
                    <h2 className="mt-1 text-sm font-bold text-slate-800">{ven.headline ?? 'Dokumen CAP VEN'}</h2>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                    {ven.alertLevel !== null && (
                        <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-600">
                            {ven.alertLevel}
                        </span>
                    )}
                    <span className="rounded-full bg-orange-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-orange-800 ring-1 ring-orange-200">
                        {polygonCount} poligon area bahaya
                    </span>
                </div>
            </div>

            <div className="space-y-4 px-5 py-4">
                <dl className="grid gap-2 text-[10px] sm:grid-cols-2">
                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                        <dt className="text-slate-400">Diterbitkan (sent)</dt>
                        <dd className="text-right font-mono font-semibold text-slate-700">
                            {ven.sent ?? 'Belum tersedia'}
                        </dd>
                    </div>
                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                        <dt className="text-slate-400">Berlaku sampai (expires)</dt>
                        <dd className="text-right font-mono font-semibold text-slate-700">
                            {ven.expires ?? 'Belum tersedia'}
                        </dd>
                    </div>
                </dl>

                {ven.areas.length > 0 && (
                    <ul className="space-y-1">
                        {ven.areas.map((area, index) => (
                            <li
                                className="flex items-start justify-between gap-3 text-[10px]"
                                key={`${area.description}-${index}`}
                            >
                                <span className="text-slate-600">{area.description ?? 'Area tanpa deskripsi'}</span>
                                <span className="shrink-0 font-mono text-slate-400">{area.polygons} poligon</span>
                            </li>
                        ))}
                    </ul>
                )}

                {ven.instruction !== null && (
                    <div className="rounded-xl border border-slate-100 bg-slate-50/70 p-4">
                        <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                            Rekomendasi resmi (verbatim)
                        </p>
                        <p className="mt-2 whitespace-pre-line text-[11px] leading-5 text-slate-700">
                            {ven.instruction}
                        </p>
                    </div>
                )}

                <div className="flex flex-wrap items-center gap-3">
                    {ven.web !== null && (
                        <a
                            className="text-[10px] font-semibold text-emerald-700 underline decoration-emerald-300 underline-offset-2"
                            href={ven.web}
                            rel="noreferrer noopener"
                            target="_blank"
                        >
                            Halaman resmi MAGMA
                        </a>
                    )}
                    <span className="text-[10px] text-slate-400">
                        Diambil {formatUnixWib(ven.fetchedAt)} WIB · {ven.senderName ?? 'PVMBG / MAGMA Indonesia'}
                    </span>
                </div>

                <p className="rounded-xl bg-amber-50/70 p-3 text-[10px] leading-4 text-amber-900/80">
                    Poligon di peta adalah <strong>area bahaya letusan</strong> yang diterbitkan pada dokumen CAP VEN,
                    bukan peta KRB. GFC tidak menambahkan atau memperluas area ini.
                </p>
            </div>
        </section>
    );
}

function CapPanel({ cap, error }: { cap: CapFeed | null; error: string | null }) {
    const entries = cap?.entries ?? [];
    const ven = entries.filter((entry) => entry.kind === 'VEN').length;
    const vona = entries.filter((entry) => entry.kind === 'VONA').length;

    return (
        <section className="rounded-2xl border border-slate-200/80 bg-white">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                <div>
                    <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">Feed publik CAP</p>
                    <h2 className="mt-1 text-sm font-bold text-slate-800">Kejadian terbaru</h2>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                    {ven > 0 && (
                        <span className="rounded-full bg-orange-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-orange-800 ring-1 ring-orange-200">
                            {ven} letusan (VEN)
                        </span>
                    )}
                    {vona > 0 && (
                        <span className="rounded-full bg-sky-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-sky-800 ring-1 ring-sky-200">
                            {vona} abu vulkanik (VONA)
                        </span>
                    )}
                    {cap?.stale && (
                        <span className="rounded-full bg-amber-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                            Mungkin tidak terkini
                        </span>
                    )}
                </div>
            </div>

            {cap?.warning && (
                <p className="mx-5 mt-4 rounded-xl bg-amber-50 px-3 py-2 text-[10px] leading-4 text-amber-900">
                    {cap.warning}
                </p>
            )}

            {error !== null && (
                <p className="mx-5 mt-4 rounded-xl bg-rose-50 px-3 py-2 text-[10px] leading-4 text-rose-900">
                    Feed CAP tidak bisa diambil: {error}
                </p>
            )}

            {entries.length > 0 ? (
                <ol className="divide-y divide-slate-100">
                    {entries.map((entry) => (
                        <li className="px-5 py-3.5" key={entry.id}>
                            <div className="flex flex-wrap items-center gap-2">
                                <span
                                    className={`rounded-md px-1.5 py-0.5 font-mono text-[9px] font-bold ${
                                        entry.kind === 'VEN' ? 'bg-orange-50 text-orange-800' : 'bg-sky-50 text-sky-800'
                                    }`}
                                >
                                    {entry.kind}
                                </span>
                                <p className="text-[11px] font-bold text-slate-800">{entry.title ?? 'Tanpa judul'}</p>
                                <span className="ml-auto font-mono text-[9px] text-slate-400">
                                    {entry.updated ?? '—'}
                                </span>
                            </div>
                            {entry.summary !== null && (
                                <p className="mt-1.5 text-[10px] leading-4 text-slate-500">{entry.summary}</p>
                            )}
                            {entry.link !== null && (
                                <a
                                    className="mt-1.5 inline-block text-[9px] font-semibold text-emerald-700 underline decoration-emerald-300 underline-offset-2"
                                    href={entry.link}
                                    rel="noreferrer noopener"
                                    target="_blank"
                                >
                                    Dokumen CAP di MAGMA
                                </a>
                            )}
                        </li>
                    ))}
                </ol>
            ) : (
                error === null && (
                    <p className="px-5 py-5 text-[10px] leading-4 text-slate-500">
                        {cap === null
                            ? 'Feed CAP belum diambil.'
                            : 'Feed CAP tidak memuat kejadian saat ini. Ini bukan berarti tidak ada aktivitas gunung api; status resmi ada di kartu tingkat aktivitas.'}
                    </p>
                )
            )}

            <p className="border-t border-slate-100 px-5 py-3 text-[10px] leading-4 text-slate-400">
                Sumber: {cap ? 'MAGMA Indonesia, PVMBG — feed CAP publik' : 'MAGMA Indonesia, PVMBG'}.
                {cap ? ` Diambil ${formatUnixWib(cap.fetchedAt)} WIB.` : ''} Judul dan ringkasan ditampilkan apa adanya.
            </p>
        </section>
    );
}

function VolcanoCard({ volcano }: { volcano: VolcanoSummary }) {
    return (
        <article className="rounded-2xl border border-slate-200/80 bg-white p-5">
            <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                    <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                        {volcano.code ?? 'TANPA KODE'}
                    </p>
                    <h2 className="mt-1.5 text-base font-bold tracking-tight text-slate-800">{volcano.name}</h2>
                </div>
                {volcano.needsVerification === true && (
                    <span className="rounded-full bg-amber-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                        Perlu verifikasi
                    </span>
                )}
            </div>

            <div className="mt-4 rounded-xl border border-slate-100 bg-slate-50/70 p-4">
                <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                    <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                        Status resmi (verbatim)
                    </p>
                    <p className="text-[10px] text-slate-500">
                        Tanggal berlaku:{' '}
                        <span className="font-semibold text-slate-700">{volcano.levelDate ?? 'Belum tersedia'}</span>
                    </p>
                </div>
                <p className="mt-2 whitespace-pre-line text-sm font-semibold leading-6 text-slate-800">
                    {volcano.levelText ?? 'Belum tersedia'}
                </p>
            </div>

            <div className="mt-3 rounded-xl border border-slate-100 p-4">
                <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                    <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                        Rekomendasi resmi (verbatim)
                    </p>
                    <p className="text-[10px] text-slate-500">
                        {volcano.recommendationKind ?? 'Jenis laporan belum tersedia'}
                        {volcano.recommendationNoticeNumber !== null && (
                            <span className="font-mono"> · No. {volcano.recommendationNoticeNumber}</span>
                        )}
                    </p>
                </div>
                <p className="mt-2 whitespace-pre-line text-[11px] leading-5 text-slate-600">
                    {volcano.recommendationText ?? 'Belum ada rekomendasi terbit untuk gunung ini.'}
                </p>
            </div>

            <dl className="mt-4 grid gap-2 text-[11px] sm:grid-cols-2">
                <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                    <dt className="text-slate-400">Tanggal berlaku</dt>
                    <dd className="text-right font-semibold text-slate-700">{volcano.levelDate ?? 'Belum tersedia'}</dd>
                </div>
                <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                    <dt className="text-slate-400">Tanggal terbit</dt>
                    <dd className="text-right font-semibold text-slate-700">
                        {volcano.recommendationPublished ?? 'Belum tersedia'}
                    </dd>
                </div>
                <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                    <dt className="text-slate-400">Jenis laporan</dt>
                    <dd className="text-right font-semibold text-slate-700">{volcano.recommendationKind ?? '—'}</dd>
                </div>
                <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                    <dt className="text-slate-400">Nomor laporan</dt>
                    <dd className="text-right font-mono text-[10px] font-semibold text-slate-700">
                        {volcano.recommendationNoticeNumber ?? '—'}
                    </dd>
                </div>
            </dl>
        </article>
    );
}

/** WIB is fixed at UTC+7; the source offsets are shown verbatim elsewhere. */
export function formatUnixWib(seconds: number | null): string | null {
    if (seconds === null) return null;
    return new Date(seconds * 1000).toLocaleString('id-ID', {
        timeZone: 'Asia/Jakarta',
        day: '2-digit',
        month: 'short',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    });
}
