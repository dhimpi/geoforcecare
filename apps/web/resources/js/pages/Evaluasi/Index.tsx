import AppLayout from '@/layouts/AppLayout';

type Metric = {
    name: string;
    method: string;
    source: string;
};

const METRICS: Metric[] = [
    {
        name: 'Waktu sampai headcount pasti',
        method: 'Stempel waktu ingest vs waktu peringatan',
        source: 'Replay sintetis',
    },
    {
        name: 'Recall keterpaparan saat booking',
        method: 'Perbandingan rute uji dengan zona resmi',
        source: 'Skenario sintetis',
    },
    {
        name: 'Recall keterpaparan saat peringatan',
        method: 'Anggota zona yang terdeteksi ledger',
        source: 'Replay sintetis',
    },
    {
        name: 'Penolakan beacon palsu / replay / relay jauh',
        method: 'Penghitung alasan penolakan',
        source: 'Suntikan serangan',
    },
    { name: 'Tingkat lolos beacon asli', method: 'Beacon valid yang diterima ledger', source: 'Replay sintetis' },
    { name: 'Latensi deteksi non-responder', method: 'Kurva Kaplan-Meier waktu respons', source: 'Replay sintetis' },
    {
        name: 'Galat prakiraan baterai (MAE / CRPS)',
        method: 'Chronos-2 vs log baterai ponsel tim',
        source: 'Log baterai nyata',
    },
    {
        name: 'Overhead daya per mode duty-cycle',
        method: 'Pengukuran baterai per jam di ponsel tim',
        source: 'Ponsel nyata',
    },
    { name: 'Throughput verifikasi beacon', method: 'Benchmark criterion', source: 'cargo bench' },
];

export default function EvaluasiIndex() {
    return (
        <AppLayout
            description="Metrik evaluasi replay. Semua nilai di bawah hanya akan diisi dari pengukuran yang bisa diulang; yang belum diukur ditulis apa adanya."
            title="Evaluasi"
        >
            <div className="space-y-4">
                <section className="rounded-2xl border border-slate-200/80 bg-white">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                        <div>
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                Metrik wajib
                            </p>
                            <h2 className="mt-1 text-sm font-bold text-slate-800">Status pengukuran</h2>
                        </div>
                        <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                            0 dari {METRICS.length} terukur
                        </span>
                    </div>

                    <div className="overflow-x-auto">
                        <table className="w-full min-w-[720px] border-collapse text-left">
                            <thead>
                                <tr className="border-b border-slate-100 text-[9px] font-bold uppercase tracking-wider text-slate-400">
                                    <th className="px-5 py-3 font-bold">Metrik</th>
                                    <th className="px-5 py-3 font-bold">Cara ukur</th>
                                    <th className="px-5 py-3 font-bold">Sumber</th>
                                    <th className="px-5 py-3 text-right font-bold">Nilai</th>
                                </tr>
                            </thead>
                            <tbody className="divide-y divide-slate-100">
                                {METRICS.map((metric) => (
                                    <tr key={metric.name}>
                                        <td className="px-5 py-3 text-[11px] font-semibold text-slate-700">
                                            {metric.name}
                                        </td>
                                        <td className="px-5 py-3 text-[10px] leading-4 text-slate-500">
                                            {metric.method}
                                        </td>
                                        <td className="px-5 py-3 text-[10px] text-slate-500">{metric.source}</td>
                                        <td className="px-5 py-3 text-right font-mono text-[10px] text-slate-300">
                                            [BELUM DIUKUR]
                                        </td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                </section>

                <p className="rounded-2xl border border-slate-200 bg-white px-5 py-4 text-[10px] leading-5 text-slate-500">
                    GFC tidak mengarang angka kinerja. Nilai pada tabel ini baru diisi setelah replay dan pengukuran
                    dijalankan, dan setiap baris akan menautkan berkas hasil mentahnya di{' '}
                    <span className="font-mono">docs/audits/</span> atau <span className="font-mono">scenarios/</span>.
                </p>
            </div>
        </AppLayout>
    );
}
