package id.geoforcecare.dtn

/**
 * Spray-and-wait copy budget (CLAUDE.md §8). Each bundle starts with [initialCopies]
 * copies; a node hands one copy to a peer only when it still has budget, so a
 * bundle spreads without flooding the mesh. The last holder keeps the payload
 * until the server acknowledges it.
 */
object SprayAndWait {
    const val initialCopies: Int = 6

    /** Copies to advertise when meeting a peer that does not have the bundle. */
    fun copiesToOffer(copiesLeft: Int, peerHasIt: Boolean): Int =
        if (peerHasIt || copiesLeft <= 0) 0 else 1

    /** Budget after handing one copy away. */
    fun afterHandoff(copiesLeft: Int): Int = (copiesLeft - 1).coerceAtLeast(0)

    /**
     * Whether this node should keep the bundle in its store: always true while it
     * is not uploaded, even at zero budget — deleting on zero would lose data.
     */
    fun keepsPayload(uploaded: Boolean): Boolean = !uploaded
}
