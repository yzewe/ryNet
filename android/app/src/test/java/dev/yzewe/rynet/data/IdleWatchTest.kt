package dev.yzewe.rynet.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class IdleWatchTest {
    private fun stat(tid: Int, name: String, user: Int, sys: Int) = "$tid ($name) S 1 1 0 0 -1 4194624 9 0 0 0 $user $sys 0 0 10 -10 30 0 100 200 300"

    @Test
    fun readsOddThreadNames() {
        assertEquals(ThreadLoad(42, "a) (b c", 7, 9), ThreadLoad.parse(stat(42, "a) (b c", 7, 9)))
        assertNull(ThreadLoad.parse(""))
    }

    @Test
    fun countsOnlyWhatWasSpentSince() {
        val old = listOf(ThreadLoad(1, "main", 100, 50), ThreadLoad(2, "RenderThread", 10, 10), ThreadLoad(3, "gone", 5, 5))
        val new = listOf(ThreadLoad(1, "main", 103, 51), ThreadLoad(2, "RenderThread", 10, 10), ThreadLoad(3, "other", 6, 5), ThreadLoad(4, "late", 1, 0))
        assertEquals(listOf(ThreadLoad(3, "other", 6, 5), ThreadLoad(1, "main", 3, 1), ThreadLoad(4, "late", 1, 0)), ThreadLoad.since(old, new))
    }

    @Test
    fun matchesCutNames() {
        assertTrue(IdleWatch.named("DefaultDispatch", "DefaultDispatcher-worker-3"))
        assertTrue(IdleWatch.named("tp-dead.example", "http-dead.example"))
        assertFalse(IdleWatch.named("RenderThread", "main"))
        assertFalse(IdleWatch.named("", "main"))
    }
}
