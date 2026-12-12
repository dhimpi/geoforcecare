import EmptyState from '@/components/EmptyState';
import VolcanoMap from '@/components/VolcanoMap';
import AppLayout from '@/layouts/AppLayout';

/**
 * Placeholder until the ledger and exposure engine feed this screen. Every
 * counter reads "—" instead of 0 so an untouched dashboard is never mistaken
 * for a measured headcount.
 */
const COUNTERS = [
    { label: 'Terdaftar di zona', hint: 'Dari ledger kehadiran' },
    { label: 'Lapor bergerak', hint: 'Setelah peringatan' },
    { label: 'Belum merespons', hint: 'Prioritas verifikasi' },
    { label: 'Sinyal bantuan', hint: 'Beacon SOS terverifikasi' },
];

export default function PoskoIndex() {
    return (
        <AppLayout
            description="Kehadiran dan kesiapan respons: headcount per zona resmi, daftar non-responder, dan prioritas SAR. Belum ada data ledger yang masuk."
            title="Posko"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                        {COUNTERS.map((counter) => (
                            <div className="rounded-2xl border border-slate-200/80 bg-white p-4" key={counter.label}>
                                <p className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    {counter.label}
                                </p>
                                <p className="mt-2 text-2xl font-bold tracking-tight text-slate-300">—</p>
                                <p className="mt-1 text-[10px] text-slate-400">{counter.hint}</p>
                            </div>
                        ))}
                    </div>

                    <section className="overflow-hidden rounded-2xl border border-slate-200/80 bg-white">
                        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                            <div>
                                <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                    Geospasial
                                </p>
                                <h2 className="mt-1 text-sm font-bold text-slate-800">Peta zona & posisi</h2>
                            </div>
                            <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                Belum ada lapisan
                            </span>
                        </div>
                        <div className="p-4">
                            <VolcanoMap className="h-[420px]" />
                        </div>
                        <p className="border-t border-slate-100 px-5 py-3 text-[10px] leading-4 text-slate-400">
                            Peta dasar: OpenStreetMap (ODbL) melalui arsip PMTiles yang di-host sendiri. Zona resmi,
                            awan probabilitas posisi, dan titik kumpul baru digambar setelah ada sumber resmi yang
                            tercatat.
                        </p>
                    </section>
                </div>

                <aside className="space-y-4">
                    <EmptyState
                        badge="Ledger kehadiran"
                        description="Belum ada bundel observasi relay yang diunggah, sehingga headcount dan daftar prioritas belum bisa dihitung. GFC tidak mengisi angka contoh di layar LIVE."
                        icon="posko"
                        title="Belum ada data kehadiran"
                    />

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
                </aside>
            </div>
        </AppLayout>
    );
}
