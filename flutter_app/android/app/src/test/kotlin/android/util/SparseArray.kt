package android.util

import java.util.TreeMap

/**
 * Pure-JVM [SparseArray] implementation scoped strictly to `src/test` so Media3's
 * `FragmentedMp4Muxer` runs real ISO BMFF fragmented MP4 muxing on host JVM unit tests
 * without Android's stubbed `android.jar` returning `null` from `get()`.
 */
class SparseArray<E> @JvmOverloads constructor(
    initialCapacity: Int = DEFAULT_INITIAL_CAPACITY,
) : Cloneable {
    private val entries = TreeMap<Int, E>()

    init {
        check(initialCapacity >= 0) { "SparseArray initialCapacity must be >= 0" }
    }

    fun get(key: Int): E? = entries[key]

    fun get(key: Int, valueIfKeyNotFound: E): E = entries[key] ?: valueIfKeyNotFound

    fun put(key: Int, value: E) {
        entries[key] = value
    }

    fun append(key: Int, value: E) {
        entries[key] = value
    }

    fun delete(key: Int) {
        entries.remove(key)
    }

    fun remove(key: Int) {
        entries.remove(key)
    }

    fun clear() {
        entries.clear()
    }

    fun size(): Int = entries.size

    fun keyAt(index: Int): Int = entries.keys.elementAt(index)

    fun valueAt(index: Int): E = entries.values.elementAt(index)

    fun indexOfKey(key: Int): Int = entries.keys.indexOf(key)

    fun contains(key: Int): Boolean = entries.containsKey(key)

    companion object {
        private const val DEFAULT_INITIAL_CAPACITY = 10
    }
}
