import EmptyState from '@/components/EmptyState';
import AppLayout from '@/layouts/AppLayout';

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

export default function BookingIndex() {
    return (
        <AppLayout
            description="Pemeriksaan keterpaparan rute terhadap zona resmi sebelum pendakian. Pemeriksaan belum aktif karena data jalur dan zona resmi belum dimuat."
            title="Booking"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <h2 className="text-sm font-bold text-slate-800">Formulir pemeriksaan rute</h2>
                            <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                Belum tersedia
                            </span>
                        </div>

                        <fieldset className="mt-4 grid gap-3 sm:grid-cols-2" disabled>
                            <label className="block">
                                <span className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    Gunung api
                                </span>
                                <select className="mt-1.5 w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] text-slate-400">
                                    <option>Belum ada data gunung</option>
                                </select>
                            </label>
                            <label className="block">
                                <span className="text-[10px] font-bold uppercase tracking-wider text-slate-400">
                                    Jalur pendakian
                                </span>
                                <select className="mt-1.5 w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-[11px] text-slate-400">
                                    <option>Belum ada graf jalur</option>
                                </select>
                            </label>
                        </fieldset>

                        <button
                            className="mt-4 w-full cursor-not-allowed rounded-xl bg-slate-100 px-4 py-2.5 text-[11px] font-bold text-slate-400 sm:w-auto"
                            disabled
                            type="button"
                        >
                            Cek keterpaparan rute
                        </button>

                        <p className="mt-3 text-[10px] leading-4 text-slate-400">
                            Tombol aktif setelah tabel gunung, graf jalur, dan zona resmi terisi. Tidak ada hasil contoh
                            yang ditampilkan di layar LIVE.
                        </p>
                    </section>

                    <EmptyState
                        badge="Mesin keterpaparan"
                        description="Belum ada zona resmi yang tersimpan, jadi rute belum bisa dibandingkan dengan radius atau sektor rekomendasi MAGMA. Teks rekomendasi asli tetap ditampilkan di halaman Live."
                        icon="booking"
                        title="Hasil pemeriksaan belum tersedia"
                    />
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
