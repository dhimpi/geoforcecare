import EmptyState from '@/components/EmptyState';
import AppLayout from '@/layouts/AppLayout';
import type { AuditLog, Mode } from '@/types';

type Props = {
    mode: Mode;
    audit: AuditLog | null;
    auditError: string | null;
};

export default function AuditIndex({ mode, audit, auditError }: Props) {
    return (
        <AppLayout
            description="Log transparansi berantai hash, daftar pencabutan, dan penghitung penolakan beacon. Data dibaca langsung dari backend GFC."
            mode={mode}
            title="Audit"
        >
            <div className="grid gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
                <div className="space-y-4">
                    {auditError !== null && (
                        <section className="rounded-2xl border border-rose-200 bg-rose-50/60 p-5">
                            <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-rose-700">
                                Log transparansi
                            </p>
                            <p className="mt-2 text-[10px] leading-4 text-rose-900">{auditError}</p>
                        </section>
                    )}

                    {audit === null ? (
                        <EmptyState
                            badge="Log transparansi"
                            description="Belum ada rantai transparansi yang bisa dibaca dari backend. Halaman ini tidak mengisi angkanya sendiri."
                            icon="audit"
                            title="Belum ada entri log"
                        />
                    ) : (
                        <>
                            <section className="rounded-2xl border border-slate-200/80 bg-white">
                                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 px-5 py-4">
                                    <div>
                                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                                            Rantai transparansi
                                        </p>
                                        <h2 className="mt-1 text-sm font-bold text-slate-800">
                                            {audit.entries.length} entri · tree size {audit.signed_tree_head.tree_size}
                                        </h2>
                                    </div>
                                    <span
                                        className={`rounded-full px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider ring-1 ${
                                            audit.chain_valid
                                                ? 'bg-emerald-50 text-emerald-800 ring-emerald-200'
                                                : 'bg-rose-50 text-rose-800 ring-rose-200'
                                        }`}
                                    >
                                        {audit.chain_valid ? 'Rantai valid' : 'Rantai tidak valid'}
                                    </span>
                                </div>

                                <dl className="grid gap-2 px-5 py-4 text-[11px] sm:grid-cols-2">
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Kepala rantai</dt>
                                        <dd className="text-right font-mono text-[10px] font-semibold text-slate-700">
                                            {shortHash(audit.signed_tree_head.head_hash)}
                                        </dd>
                                    </div>
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Ditandatangani</dt>
                                        <dd className="text-right font-semibold text-slate-700">
                                            {formatUnixWib(audit.signed_tree_head.signed_at) ?? '—'} WIB
                                        </dd>
                                    </div>
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Waktu server</dt>
                                        <dd className="text-right font-semibold text-slate-700">
                                            {formatUnixWib(audit.server_time) ?? '—'} WIB
                                        </dd>
                                    </div>
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Entri terakhir</dt>
                                        <dd className="text-right font-mono text-[10px] font-semibold text-slate-700">
                                            {audit.entries.length > 0
                                                ? shortHash(audit.entries[audit.entries.length - 1]?.entry_hash)
                                                : '—'}
                                        </dd>
                                    </div>
                                </dl>

                                <p className="border-t border-slate-100 px-5 py-3 text-[10px] leading-4 text-slate-400">
                                    Verifikasi rantai dilakukan backend terhadap kunci akar Ed25519; halaman ini
                                    menampilkan hasilnya, bukan menghitung ulang.
                                </p>
                            </section>

                            <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <h2 className="text-sm font-bold text-slate-800">Pencabutan</h2>
                                    <span className="rounded-full bg-slate-100 px-2.5 py-1 text-[9px] font-bold uppercase tracking-wider text-slate-500">
                                        seq {audit.revocation?.seq_no ?? 0}
                                    </span>
                                </div>
                                <dl className="mt-3 grid gap-2 text-[11px] sm:grid-cols-2">
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Perangkat dicabut</dt>
                                        <dd className="text-right font-semibold text-slate-700">
                                            {audit.revocation?.revoked_device_ids.length ?? 0}
                                        </dd>
                                    </div>
                                    <div className="flex items-baseline justify-between gap-3 rounded-xl bg-slate-50 px-3 py-2">
                                        <dt className="text-slate-400">Perjalanan dicabut</dt>
                                        <dd className="text-right font-semibold text-slate-700">
                                            {audit.revocation?.revoked_trip_ids.length ?? 0}
                                        </dd>
                                    </div>
                                </dl>
                            </section>
                        </>
                    )}
                </div>

                <aside className="space-y-4">
                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">
                            Penolakan per alasan
                        </p>
                        {audit === null ? (
                            <p className="mt-2 text-[10px] leading-4 text-slate-500">
                                Belum ada data. Angka nol tidak ditampilkan sebelum ada ingest.
                            </p>
                        ) : (
                            <div className="mt-3 space-y-4">
                                {Object.entries(audit.rejection_counts).map(([modeKey, counts]) => (
                                    <div key={modeKey}>
                                        <p className="text-[10px] font-bold uppercase tracking-wider text-slate-500">
                                            {modeKey}
                                        </p>
                                        {Object.keys(counts).length === 0 ? (
                                            <p className="mt-1 text-[10px] text-slate-400">Tidak ada penolakan.</p>
                                        ) : (
                                            <ul className="mt-1 divide-y divide-slate-100">
                                                {Object.entries(counts).map(([reason, count]) => (
                                                    <li
                                                        className="flex items-center justify-between gap-3 py-1.5"
                                                        key={`${modeKey}-${reason}`}
                                                    >
                                                        <span className="font-mono text-[10px] text-slate-600">
                                                            {reason}
                                                        </span>
                                                        <span className="font-mono text-[10px] text-slate-500">
                                                            {count}
                                                        </span>
                                                    </li>
                                                ))}
                                            </ul>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </section>

                    <section className="rounded-2xl border border-slate-200/80 bg-white p-5">
                        <p className="text-[10px] font-bold uppercase tracking-[0.16em] text-slate-400">Sumber data</p>
                        <p className="mt-2 text-[10px] leading-4 text-slate-500">
                            <span className="font-mono">GET /api/v1/gfc/audit/log</span> — entri rantai, signed tree
                            head, hasil verifikasi, revokasi terbaru, dan penghitung penolakan untuk kedua mode.
                        </p>
                    </section>
                </aside>
            </div>
        </AppLayout>
    );
}

function shortHash(value: string | number[] | undefined): string {
    if (value === undefined) return '—';
    if (typeof value === 'string') {
        return value.length > 16 ? `${value.slice(0, 16)}…` : value;
    }
    const hex = value.map((byte) => byte.toString(16).padStart(2, '0')).join('');
    return hex.length > 16 ? `${hex.slice(0, 16)}…` : hex;
}

function formatUnixWib(seconds: number | null | undefined): string | null {
    if (seconds === null || seconds === undefined) return null;
    return new Date(seconds * 1000).toLocaleString('id-ID', {
        timeZone: 'Asia/Jakarta',
        day: '2-digit',
        month: 'short',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
    });
}
