package id.geoforcecare.mesh

/**
 * Adaptive duty-cycle states from CLAUDE.md §8. Every interval is a design
 * target, not a measurement: power use is only ever reported from a recorded
 * battery log (Evaluasi).
 *
 * The cycle is "radio on" for [advertiseWindowMs] + [scanWindowMs], then quiet
 * for [pauseMs]. [radioRatio] is the analytic fraction of time the radio is on —
 * useful for reasoning, not a battery claim.
 */
enum class DutyMode(
    val label: String,
    val advertiseWindowMs: Long,
    val scanWindowMs: Long,
    val pauseMs: Long,
    val gpsEveryMs: Long,
    val relaysBundles: Boolean,
) {
    CAMP("Camp", 4_000, 1_500, 54_000, 0, true),
    TREK("Trek", 3_000, 2_000, 25_000, 15_000, true),
    BURST("Burst", 1_500, 8_000, 5_000, 5_000, true),
    STANDBY("Siaga", 2_000, 8_000, 2_000, 5_000, true),
    RESERVE("Cadangan", 8_000, 2_000, 50_000, 0, false),
    GATEWAY("Gateway", 1_000, 20_000, 2_000, 15_000, true),
    ;

    val cycleMs: Long
        get() = advertiseWindowMs + scanWindowMs + pauseMs

    /** Fraction of the cycle with the radio on (0.0–1.0). Not a power figure. */
    val radioRatio: Double
        get() = if (cycleMs <= 0) 0.0 else (advertiseWindowMs + scanWindowMs).toDouble() / cycleMs

    companion object {
        /**
         * The mode the state machine would pick on its own: an SOS or an active
         * signed alert wins, then low battery, then motion.
         */
        fun automatic(
            sos: Boolean,
            alertActive: Boolean,
            batteryPercent: Int,
            moving: Boolean,
            gateway: Boolean,
            campMinutes: Long,
        ): DutyMode = when {
            gateway -> GATEWAY
            sos || alertActive -> STANDBY
            batteryPercent in 0..15 -> RESERVE
            moving -> TREK
            campMinutes >= 20 -> CAMP
            else -> BURST
        }
    }
}
