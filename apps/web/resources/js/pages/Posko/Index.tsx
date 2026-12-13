import { useEffect, useMemo, useState } from 'react';

import EmptyState from '@/components/EmptyState';
import VolcanoMap, { type VolcanoPoint } from '@/components/VolcanoMap';
import AppLayout from '@/layouts/AppLayout';
import type { Headcount, Mode, Responder, VolcanoSummary } from '@/types';

/**
 * Headcount is measured, never synthetic: the four counters come straight from
 * `POST /api/v1/gfc/headcount`, which reads `presence_current` for the active
 * mode. Until the first response, every card reads "-" instead of 0 so an
 * untouched dashboard is never mistaken for a measured count.
 *
 * `responders` is the optional server contract for the SAR list:
 *   responders?: Responder[]
 *   alert_at?: number | null
 *   heuristic?: boolean
 * When the backend has not computed it yet the card explains the wait instead
 * of inventing trips. The heuristic (if enabled) is ledger-based, not a model
 * prediction; `DetectResponses` remains the full ML path.
 */
type Props = {
    mode: Mode;
    volcanoes: VolcanoSummary[];
    responders?: Responder[];
    alert_at?: number | null;
    heuristic?: boolean;
};

const CARD_STYLE = 'rounded-2xl border border-slate-200/80 bg-white p-4';
const LABEL_STYLE = 'text-[10px] font-bold uppercase tracking-wider text-slate-400';
const HINT_STYLE = 'mt-1 text-[10px] text-slate-400';

const PRIORITY_ORDER: Record<Responder['priority'], number> = { P1: 0, P2: 1, P3: 2 };

function shortTrip(tripIdHex: string): string {
    return tripIdHex.length > 10 ? `${tripIdHex.slice(0, 10)}…` : tripIdHex;
}

function formatSeen(lastSeen: number | null): string {
    if (lastSeen === null) return 'belum pernah';
    return new Date(lastSeen * 1000).toLocaleString('id-ID', {
        day: '2-digit',
        month: 'short',
        hour: '2-digit',
        minute: '2-digit',
    });
}

function batteryPercent(level: number | null): string {
    if (level === null) return '—';
    return `${Math.round((Math.min(7, Math.max(0, level)) * 100) / 7)}%`;
}

function priorityClass(priority: Responder['priority']): string {
    switch (priority) {
        case 'P1':
            return 'bg-rose-50 text-rose-800 ring-rose-200';
        case 'P2':
            return 'bg-amber-50 text-amber-800 ring-amber-200';
        default:
            return 'bg-slate-100 text-slate-600 ring-slate-200';
    }
}

export default function PoskoIndex({ mode, volcanoes, responders, alert_at, heuristic }: Props) {
    const initialCode = volcanoes.find((volcano) => volcano.code !== null)?.code ?? null;
    const [code, setCode] = useState<string | null>(initialCode);
    const [headcount, setHeadcount] = useState<Headcount | null>(null);
    const [error, setError] = useState<string | null>(null);

    const points: VolcanoPoint[] = useMemo(
        () =>
            volcanoes.flatMap((volcano) =>
                volcano.code !== null && volcano.latitude !== null && volcano.longitude !== null
                    ? [
                          {
                              code: volcano.code,
                              name: volcano.name,
                              latitude: volcano.latitude,
                              longitude: volcano.longitude,
                              levelRank: volcano.levelRank,
                              levelText: volcano.levelText ?? '',
                          },
                      ]
                    : [],
            ),
        [volcanoes],
    );

    const sortedResponders = useMemo(
        () =>
            (responders ?? [])
                .slice()
                .sort(
                    (a, b) =>
                        PRIORITY_ORDER[a.priority] - PRIORITY_ORDER[b.priority] ||
                        (a.last_seen ?? 0) - (b.last_seen ?? 0),
                ),
        [responders],
    );

    useEffect(() => {
        let cancelled = false;
        setHeadcount(null);
        setError(null);

        const load = async () => {
            try {
                const response = await fetch('/api/v1/gfc/headcount', {
                    method: 'POST',
                    headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
                    // `waypoints` is part of the shared request shape but the
                    // headcount handler never reads it.
                    body: JSON.stringify({ mode, volcano_code: code ?? undefined, waypoints: [] }),
                });
                const body = (await response.json().catch(() => null)) as (Headcount & { error?: string; message?: string }) | null;
                if (cancelled) return;
                if (!response.ok) {
                    setError(body?.error ?? body?.message ?? `Server menolak permintaan (HTTP ${response.status}).`);
                    return;
                }
                if (body === null || body.ok !== true) {
                    setError('Respons headcount tidak dikenali.');
                    return;
                }
                setHeadcount(body);
            } catch {
                if (!cancelled) setError('Server headcount tidak dapat dihubungi.');
            }
        };

        void load();
        return () => {
            cancelled = true;
        };
    }, [mode, code]);

    const counters = [
        {
            label: 'Terdaftar di zona',
            hint: 'Dari ledger kehadiran',
            value: headcount?.total_inside,
        },
        {
            label: 'Lapor bergerak',
            hint: 'Setelah peringatan',
            value: headcount === null ? undefined : headcount.total_inside - headcount.stationary_count,
        },
        {
            label: 'Belum merespons',
            hint: 'Prioritas verifikasi',
            value: headcount?.stationary_count,
        },
        {
            label: 'Sinyal bantuan',
            hint: 'Beacon SOS terverifikasi',
            value: headcount?.sos_count,
        },
    ];

    return (
        <AppLayout
            description="Kehadiran dan kesiapan respons: headcount per zona resmi, daftar non-responder, dan prioritas SAR. Angka diambil dari projection ledger, bukan contoh."
            mode={mode}
            title="Posko"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                        {counters.map((counter) => (
                            <div className={CARD_STYLE} key={counter.label}>
                                <p className={LABEL_STYLE}>{counter.label}</p>
                                <p className="mt-2 text-2xl font-bold tracking-tight text-slate-800">
                                    {counter.value ?? '—'}
                                </p>
                                <p className={HINT_STYLE}>{counter.hint}</p>
                            </div>
                        ))}
                    </div>

                    <section className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white">
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                            <div>
                                <p className={LABEL_STYLE}>Geospasial</p>
                                <h2 className="mt-1 text-sm font-bold text-slate-800">Peta zona &amp; posisi</h2>
                            </div>
                            {volcanoes.length > 0 ? (
                                <label className="flex items-center gap-1.5">
                                    <span className="sr-only">Gunung api</span>
                                    <select
                                        className="rounded-full border border-slate-200 bg-white px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-600 outline-none focus:border-emerald-300"
                                        onChange={(event) => setCode(event.target.value)}
                                        value={code ?? ''}
                                    >
                                        {volcanoes.map((volcano) => (
                                            <option key={volcano.code ?? volcano.name} value={volcano.code ?? ''}>
                                                {volcano.name}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                            ) : (
                                <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                    Belum ada lapisan
                                </span>
                            )}
                        </div>
                        <div className="p-4">
                            <VolcanoMap className="h-[420px]" volcanoes={points} />
                        </div>
                        <p className="border-t border-slate-100 px-5 py-3 text-[10px] leading-4 text-slate-400">
                            Peta dasar: OpenStreetMap (ODbL) melalui arsip PMTiles yang di-host sendiri.
                            {headcount !== null && (
                                <>
                                    {' '}
                                    Zona headcount: <span className="font-mono">{headcount.zone_id}</span> (
                                    {headcount.attribution.source ?? 'sumber tidak dicatat'}).
                                </>
                            )}{' '}
                            Awan probabilitas posisi dan titik kumpul baru digambar setelah ada sumber resmi yang
                            tercatat.
                        </p>
                    </section>
                </div>

                <aside className="space-y-4">
                    {error !== null ? (
                        <section className="rounded-2xl border border-rose-200/70 bg-rose-50/60 p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-rose-800">
                                Headcount tidak tersedia
                            </p>
                            <p className="mt-2 text-[10px] leading-4 text-rose-900/80">{error}</p>
                        </section>
                    ) : headcount !== null ? (
                        <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                            <div className="flex items-start justify-between gap-2">
                                <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                    Zona resmi aktif
                                </p>
                                {headcount.mode === 'SIMULASI' && (
                                    <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                                        SIMULASI
                                    </span>
                                )}
                            </div>
                            <p className="mt-2 text-[11px] leading-5 text-slate-600">
                                {headcount.recommendation_text}
                            </p>
                            <dl className="mt-3 space-y-1.5 text-[10px]">
                                <div className="flex items-start justify-between gap-3">
                                    <dt className="text-slate-400">Jejak keluar jalur</dt>
                                    <dd className="font-semibold text-slate-600">{headcount.off_trail_count}</dd>
                                </div>
                                <div className="flex items-start justify-between gap-3">
                                    <dt className="text-slate-400">Verifikasi zona</dt>
                                    <dd className="text-right font-semibold text-slate-600">
                                        {headcount.needs_manual_verification
                                            ? 'Perlu verifikasi manual'
                                            : 'Tidak perlu'}
                                    </dd>
                                </div>
                                <div className="flex items-start justify-between gap-3">
                                    <dt className="text-slate-400">Sumber</dt>
                                    <dd className="text-right font-semibold text-slate-600">
                                        {headcount.attribution.source ?? 'Tidak dicatat'}
                                    </dd>
                                </div>
                            </dl>
                        </section>
                    ) : (
                        <EmptyState
                            badge="Ledger kehadiran"
                            description="Menunggu projection presence_current untuk mode aktif. GFC tidak mengisi angka contoh di layar LIVE."
                            icon="posko"
                            title="Memuat headcount"
                        />
                    )}

                    {responders !== undefined ? (
                        <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                            <div className="flex items-start justify-between gap-2">
                                <div>
                                    <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                        Prioritas SAR
                                    </p>
                                    <p className="mt-1 text-sm font-bold text-slate-800">
                                        {sortedResponders.length} non-responder
                                    </p>
                                </div>
                                {mode === 'SIMULASI' && (
                                    <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                                        SIMULASI
                                    </span>
                                )}
                            </div>

                            {heuristic === true && (
                                <p className="mt-2 text-[10px] leading-4 text-slate-500">
                                    Heuristik ledger (SOS, keluar jalur, diam setelah peringatan), bukan
                                    prediksi. DetectResponses belum aktif.
                                </p>
                            )}
                            {alert_at != null && (
                                <p className="mt-1 text-[10px] text-slate-400">
                                    Peringatan aktif terakhir: {formatSeen(alert_at)}
                                </p>
                            )}

                            {sortedResponders.length === 0 ? (
                                <p className="mt-3 rounded-xl bg-slate-50 p-3 text-[10px] leading-4 text-slate-500">
                                    Tidak ada perjalanan yang masuk kriteria non-responder saat ini.
                                </p>
                            ) : (
                                <ul className="mt-3 space-y-2">
                                    {sortedResponders.map((responder) => (
                                        <li
                                            className="rounded-xl border border-slate-200/80 p-3"
                                            key={responder.trip_id_hex}
                                        >
                                            <div className="flex items-center justify-between gap-2">
                                                <span className="font-mono text-[11px] font-semibold text-slate-700">
                                                    {shortTrip(responder.trip_id_hex)}
                                                </span>
                                                <span
                                                    className={`rounded-full px-2 py-0.5 text-[9px] font-bold ring-1 ${priorityClass(
                                                        responder.priority,
                                                    )}`}
                                                >
                                                    {responder.priority}
                                                </span>
                                            </div>
                                            <p className="mt-1 text-[10px] leading-4 text-slate-600">
                                                {responder.reason}
                                            </p>
                                            <div className="mt-1.5 flex flex-wrap gap-x-3 gap-y-1 text-[9px] text-slate-400">
                                                <span>Terakhir: {formatSeen(responder.last_seen)}</span>
                                                <span>Baterai: {batteryPercent(responder.battery_level)}</span>
                                                {responder.sos && (
                                                    <span className="font-bold text-rose-700">SOS</span>
                                                )}
                                                {responder.off_trail && (
                                                    <span className="font-bold text-amber-700">Keluar jalur</span>
                                                )}
                                                {!responder.moving && <span>Diam</span>}
                                            </div>
                                        </li>
                                    ))}
                                </ul>
                            )}
                        </section>
                    ) : (
                        <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                Yang akan tampil di sini
                            </p>
                            <ul className="mt-3 space-y-2.5 text-[11px] leading-5 text-slate-600">
                                <li>Ekspektasi jumlah orang di dalam zona resmi, beserta interval ketidakpastian.</li>
                                <li>Daftar perjalanan yang belum merespons, diurutkan menurut waktu diam.</li>
                                <li>Prakiraan baterai per perjalanan agar prioritas SAR memperhitungkan daya ponsel.</li>
                                <li>Setiap angka menautkan asal observasinya di halaman Audit.</li>
                            </ul>
                        </section>
                    )}
                </aside>
            </div>
        </AppLayout>
    );
}
