import androidx.camera.camera2.interop.Camera2Interop

fun main() {
    val clazz = Camera2Interop.Extender::class.java
    clazz.methods.forEach { println(it.name) }
}
