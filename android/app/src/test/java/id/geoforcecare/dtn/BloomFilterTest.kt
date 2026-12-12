package id.geoforcecare.dtn

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BloomFilterTest {
    @Test
    fun `members are always found`() {
        val filter = BloomFilter()
        val ids = (0 until 200).map { "bundle-$it" }
        ids.forEach(filter::add)
        ids.forEach { assertTrue("harus ada: $it", filter.mightContain(it)) }
    }

    @Test
    fun `non-members are filtered often enough`() {
        val filter = BloomFilter()
        (0 until 100).forEach { filter.add("bundle-$it") }
        val falsePositives = (0 until 1_000).count { filter.mightContain("other-$it") }
        assertTrue("false positive terlalu tinggi: $falsePositives", falsePositives < 100)
    }

    @Test
    fun `round trip keeps the bits`() {
        val filter = BloomFilter()
        listOf("a", "b", "c").forEach(filter::add)
        val restored = BloomFilter.fromBytes(filter.toByteArray())
        assertEquals(filter.setBits(), restored.setBits())
        assertTrue(restored.mightContain("a"))
        assertFalse(restored.mightContain("zzz-bukan-anggota"))
    }
}
