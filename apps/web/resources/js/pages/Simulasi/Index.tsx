import EmptyState from '@/components/EmptyState';
import AppLayout from '@/layouts/AppLayout';

const SCENARIO = [
    { label: 'Gunung', value: 'Marapi (skenario sintetis)' },
    { label: 'Pendaki sintetis', value: '75 agen' },
    { label: 'Zona', value: 'Radius 3 km dari titik kawah (sintetis)' },
    { label: 'Peringatan', value: 'Ditentukan di scenario.toml' },
    { label: 'Status', value: 'Belum dijalankan' },
];

const DEMOS = [
    { id: 'T1', name: 'Booking rute menembus zona resmi', evidence: 'Peringatan sebelum naik' },
    { id: 'T2', name: 'Suntik beacon palsu + replay', evidence: 'Ditolak, penghitung Audit naik' },
    { id: 'T3', name: 'Relay antar ponsel, satu turun ke Wi-Fi', evidence: 'Unggah otomatis + tanda terima' },
    { id: 'T4', name: 'Sebaran peringatan bertanda tangan offline', evidence: 'Asli tampil, versi diubah ditolak' },
    { id: 'T5', name: 'Replay 75 pendaki + peringatan', evidence: 'Headcount, non-responder, prioritas SAR' },
    { id: 'T6', name: 'Ubah mode duty-cycle', evidence: 'Prakiraan baterai bergeser' },
];

export default function SimulasiIndex() {
    return (
        <AppLayout
            description="Kontrol skenario sintetis dan bukti demo. Seluruh hasil di layar ini berlabel SIMULASI dan tidak pernah dibaca oleh mode LIVE."
            mode="SIMULASI"
            title="Simulasi"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    <EmptyState
                        badge="gfc-sim"
                        description="Simulator belum dijalankan. Tidak ada agen sintetis yang bergerak, tidak ada bundel yang dikirim ke ingest, dan tidak ada angka hasil yang bisa ditampilkan."
                        icon="simulasi"
                        title="Belum ada skenario berjalan"
                    />

                    <section className="rounded-2xl border border-slate-200/80 bg-white">
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                            <h2 className="text-sm font-bold text-slate-800">Uji demo untuk juri</h2>
                            <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                Rencana
                            </span>
                        </div>
                        <ul className="divide-y divide-slate-100">
                            {DEMOS.map((demo) => (
                                <li className="flex flex-wrap items-baseline gap-x-3 gap-y-1 px-5 py-3" key={demo.id}>
                                    <span className="rounded-md bg-slate-100 px-1.5 py-0.5 font-mono text-[9px] font-bold text-slate-500">
                                        {demo.id}
                                    </span>
                                    <span className="text-[11px] font-semibold text-slate-700">{demo.name}</span>
                                    <span className="ml-auto text-[10px] text-slate-400">{demo.evidence}</span>
                                </li>
                            ))}
                        </ul>
                    </section>
                </div>

                <aside className="space-y-4">
                    <section className="rounded-2xl border border-amber-200/70 bg-white p-5">
                        <div className="flex items-center justify-between gap-2">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-amber-800">
                                Skenario aktif
                            </p>
                            <span className="rounded-full bg-amber-50 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-amber-800 ring-1 ring-amber-200">
                                Sintetis
                            </span>
                        </div>
                        <h2 className="mt-2 text-sm font-bold text-slate-800">marapi-2023</h2>
                        <dl className="mt-4 space-y-2.5">
                            {SCENARIO.map((row) => (
                                <div className="flex items-start justify-between gap-3" key={row.label}>
                                    <dt className="text-[10px] text-slate-400">{row.label}</dt>
                                    <dd className="text-right text-[10px] font-semibold text-slate-700">{row.value}</dd>
                                </div>
                            ))}
                        </dl>
                        <p className="mt-4 rounded-xl bg-amber-50/70 p-3 text-[10px] leading-4 text-amber-900/80">
                            Parameter ini adalah masukan sintetis untuk pengujian sistem, bukan rekonstruksi kejadian
                            nyata dan tidak memakai data pribadi korban.
                        </p>
                    </section>

                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">Cara jalan</p>
                        <p className="mt-2 text-[10px] leading-4 text-slate-500">
                            <span className="font-mono">just sim scenario=marapi-2023</span> menjalankan{' '}
                            <span className="font-mono">gfc-sim</span>: bundel pendaki sintetis diverifikasi di ledger
                            dalam memori, lalu ringkasannya (diterima/ditolak, headcount zona sintetis) dicetak di
                            terminal dengan <span className="font-mono">mode=SIMULASI</span>. Hasilnya belum dikirim ke
                            server ini dan tidak pernah tampil di halaman Live.
                        </p>
                    </section>
                </aside>
            </div>
        </AppLayout>
    );
}
