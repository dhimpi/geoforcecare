import { useMemo, useState } from 'react';

import EmptyState from '@/components/EmptyState';
import AppLayout from '@/layouts/AppLayout';
import type { Mode, VolcanoSummary } from '@/types';

const STEPS = [
    {
        step: '01',
        title: 'Pilih gunung & jalur',
        body: 'Alur meniru platform resmi Kemenhut (AKTN): pilih taman nasional, lalu jalur pendakian yang tersedia.',
    },
    {
        step: '02',
        title: 'Cek keterpaparan rute',
        body: 'Rute dibandingkan dengan zona resmi aktif dari rekomendasi MAGMA. Hasilnya peringatan, bukan izin naik.',
    },
    {
        step: '03',
        title: 'Aktifkan perangkat',
        body: 'Setelah booking, perangkat pendaki didaftarkan agar beacon-nya bisa diverifikasi saat berada di jalur.',
    },
];

type Props = {
    mode: Mode;
    volcanoes: VolcanoSummary[];
};

type CheckResult = {
    ok: boolean;
    mode: Mode;
    blocked_by_active_zone: boolean;
    intersecting_zone_count: number;
    manual_review_count: number;
    recommendation_text: string;
    needs_manual_verification: boolean;
    attribution?: { source?: string; volcano_code?: string; watermark?: string };
    error?: string;
};

type Waypoint = { lat: number; lon: number };

function parseWaypoints(raw: string): Waypoint[] | null {
    const points: Waypoint[] = [];
    for (const line of raw.split('\n')) {
        const trimmed = line.trim();
        if (trimmed === '') continue;
        const [latRaw, lonRaw] = trimmed.split(/[\s,]+/);
        const lat = Number(latRaw);
        const lon = Number(lonRaw);
        if (!Number.isFinite(lat) || !Number.isFinite(lon)) return null;
        if (Math.abs(lat) > 90 || Math.abs(lon) > 180) return null;
        points.push({ lat, lon });
    }
    return points.length > 0 ? points : null;
}

export default function BookingIndex({ mode, volcanoes }: Props) {
    const [code, setCode] = useState<string>(volcanoes.find((volcano) => volcano.code !== null)?.code ?? '');
    const [waypointText, setWaypointText] = useState('');
    const [result, setResult] = useState<CheckResult | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [checking, setChecking] = useState(false);

    const selected = volcanoes.find((volcano) => volcano.code === code) ?? null;
    const waypoints = useMemo(() => parseWaypoints(waypointText), [waypointText]);
    const canSubmit = waypoints !== null && waypoints.length >= 2 && selected !== null && !checking;

    const checkRoute = async () => {
        if (waypoints === null || selected === null) return;
        setChecking(true);
        setError(null);
        setResult(null);
        try {
            const response = await fetch('/api/v1/gfc/booking/check', {
                method: 'POST',
                headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    mode,
                    volcano_code: selected.code,
                    waypoints,
                }),
            });
            const body = (await response.json().catch(() => null)) as CheckResult | null;
            if (!response.ok) {
                setError(body?.error ?? `Server menolak permintaan (HTTP ${response.status}).`);
                return;
            }
            setResult(body);
        } catch {
            setError('Server pemeriksaan rute tidak dapat dihubungi.');
        } finally {
            setChecking(false);
        }
    };

    return (
        <AppLayout
            description="Pemeriksaan keterpaparan rute terhadap zona resmi sebelum pendakian. Daftar gunung berasal dari MAGMA; rute diisi sebagai waypoint manual sampai graf jalur dirilis."
            mode={mode}
            title="Booking"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <h2 className="text-sm font-bold text-slate-800">Formulir pemeriksaan rute</h2>
                            <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                Waypoint manual
                            </span>
                        </div>

                        <div className="mt-4 grid gap-3 sm:grid-cols-2">
                            <label className="block">
                                <span className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    Gunung api
                                </span>
                                <select
                                    className="mt-1.5 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-[11px] text-slate-700 outline-none focus:border-emerald-300 disabled:bg-slate-50 disabled:text-slate-400"
                                    disabled={volcanoes.length === 0}
                                    onChange={(event) => setCode(event.target.value)}
                                    value={code}
                                >
                                    {volcanoes.length === 0 ? (
                                        <option value="">Belum ada data gunung</option>
                                    ) : (
                                        volcanoes.map((volcano) => (
                                            <option key={volcano.code ?? volcano.name} value={volcano.code ?? ''}>
                                                {volcano.name}
                                                {volcano.levelText !== null ? ` — ${volcano.levelText}` : ''}
                                            </option>
                                        ))
                                    )}
                                </select>
                            </label>
                            <label className="block">
                                <span className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    Jalur pendakian
                                </span>
                                <select
                                    className="mt-1.5 w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] text-slate-400"
                                    disabled
                                >
                                    <option>Graf jalur belum dirilis</option>
                                </select>
                            </label>
                            <label className="block sm:col-span-2">
                                <span className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    Waypoint rute (satu <span className="font-mono">lat,lon</span> per baris)
                                </span>
                                <textarea
                                    className="mt-1.5 min-h-24 w-full rounded-xl border border-slate-200 bg-white px-3 py-2 font-mono text-[11px] text-slate-700 outline-none focus:border-emerald-300"
                                    onChange={(event) => setWaypointText(event.target.value)}
                                    placeholder={'-0.3810, 100.4730\n-0.3805, 100.4735'}
                                    value={waypointText}
                                />
                                <span className="mt-1 block text-[10px] text-slate-400">
                                    {waypointText.trim() === ''
                                        ? 'Isi minimal dua titik; rute dibandingkan dengan zona gunung terpilih.'
                                        : waypoints === null
                                          ? 'Format tidak valid: gunakan angka lat,lon (mis. -0.3810, 100.4730).'
                                          : waypoints.length < 2
                                            ? `${waypoints.length} waypoint; minimal dua titik agar rute bisa diperiksa.`
                                            : `${waypoints.length} waypoint siap dikirim.`}
                                </span>
                            </label>
                        </div>

                        <button
                            className="mt-4 w-full rounded-xl bg-emerald-800 px-4 py-2.5 text-[11px] font-bold text-white transition hover:bg-emerald-700 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400 sm:w-auto"
                            disabled={!canSubmit}
                            onClick={() => void checkRoute()}
                            type="button"
                        >
                            {checking ? 'Memeriksa…' : 'Cek keterpaparan rute'}
                        </button>

                        <p className="mt-3 text-[10px] leading-4 text-slate-400">
                            Memanggil <span className="font-mono">POST /api/v1/gfc/booking/check</span> dengan mode server.
                            Graf jalur belum dirilis, jadi waypoint diisi manual; tidak ada rute contoh yang dikirim.
                        </p>
                    </section>

                    {error !== null ? (
                        <section className="rounded-2xl border border-rose-200/70 bg-rose-50/60 p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-rose-800">
                                Pemeriksaan tidak tersedia
                            </p>
                            <p className="mt-2 text-[10px] leading-4 text-rose-900/80">{error}</p>
                        </section>
                    ) : result !== null ? (
                        <section
                            className={`rounded-2xl border p-5 ${
                                result.blocked_by_active_zone
                                    ? 'border-rose-200/70 bg-rose-50/60'
                                    : 'border-emerald-200 bg-emerald-50'
                            }`}
                        >
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <p
                                    className={`text-[10px] font-bold uppercase tracking-[0.16em] ${
                                        result.blocked_by_active_zone ? 'text-rose-800' : 'text-emerald-800'
                                    }`}
                                >
                                    {result.blocked_by_active_zone
                                        ? 'Rute berada di dalam zona aktif'
                                        : 'Rute tidak memotong zona aktif'}
                                </p>
                                {result.mode === 'SIMULASI' && (
                                    <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                                        SIMULASI
                                    </span>
                                )}
                            </div>
                            <p className="mt-2 text-[11px] leading-5 text-slate-700">
                                {result.blocked_by_active_zone
                                    ? 'Rute memotong zona yang disebut rekomendasi resmi. Ini peringatan, bukan izin atau larangan resmi.'
                                    : 'Tidak ada titik waypoint yang jatuh di dalam zona resmi yang tersedia saat ini.'}
                            </p>
                            <dl className="mt-3 grid gap-1.5 text-[10px] sm:grid-cols-2">
                                <div className="flex items-center justify-between gap-3 rounded-lg bg-white px-3 py-2">
                                    <dt className="text-slate-400">Zona terpotong</dt>
                                    <dd className="font-semibold text-slate-700">{result.intersecting_zone_count}</dd>
                                </div>
                                <div className="flex items-center justify-between gap-3 rounded-lg bg-white px-3 py-2">
                                    <dt className="text-slate-400">Perlu verifikasi manual</dt>
                                    <dd className="font-semibold text-slate-700">{result.manual_review_count}</dd>
                                </div>
                            </dl>
                            <p className="mt-3 text-[10px] leading-4 text-slate-500">
                                Rekomendasi acuan: {result.recommendation_text}
                            </p>
                            <p className="mt-1 text-[9px] text-slate-400">
                                Sumber zona: {result.attribution?.source ?? 'tidak dicatat'}
                            </p>
                        </section>
                    ) : (
                        <EmptyState
                            badge="Mesin keterpaparan"
                            description="Isi waypoint rute lalu jalankan pemeriksaan. Hasilnya memakai zona resmi yang dibentuk dari teks rekomendasi MAGMA untuk gunung terpilih."
                            icon="booking"
                            title="Hasil pemeriksaan belum tersedia"
                        />
                    )}

                    {selected !== null && selected.recommendationText !== null && (
                        <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                Rekomendasi resmi untuk {selected.name}
                            </p>
                            <p className="mt-2 text-[11px] leading-5 text-slate-600">{selected.recommendationText}</p>
                            <p className="mt-2 text-[10px] text-slate-400">
                                {selected.recommendationKind ?? 'Jenis laporan belum tersedia'}
                                {selected.recommendationPublished !== null
                                    ? ` — terbit ${selected.recommendationPublished}`
                                    : ''}
                            </p>
                        </section>
                    )}
                </div>

                <aside className="space-y-4">
                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">Alur rencana</p>
                        <ol className="mt-4 space-y-4">
                            {STEPS.map((item) => (
                                <li className="flex gap-3" key={item.step}>
                                    <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-emerald-50 text-[10px] font-bold text-emerald-800">
                                        {item.step}
                                    </span>
                                    <span>
                                        <span className="block text-[11px] font-bold text-slate-700">{item.title}</span>
                                        <span className="mt-1 block text-[10px] leading-4 text-slate-500">
                                            {item.body}
                                        </span>
                                    </span>
                                </li>
                            ))}
                        </ol>
                    </section>

                    <section className="rounded-2xl border border-amber-200/70 bg-amber-50/60 p-5">
                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-amber-800">Batas peran</p>
                        <p className="mt-2 text-[10px] leading-4 text-amber-900/80">
                            GFC tidak menerbitkan izin pendakian dan tidak memerintahkan evakuasi. Peringatan pada
                            langkah ini hanya menandai bahwa rute berada di dalam zona yang disebut rekomendasi resmi
                            PVMBG.
                        </p>
                    </section>
                </aside>
            </div>
        </AppLayout>
    );
}
