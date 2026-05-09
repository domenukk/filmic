import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.robolectric.shadows.ShadowLooper

fun main() {
    println("Start")
    val channel = Channel<Any>()

    runBlocking {
        println("Inside runBlocking")

        launch(kotlinx.coroutines.Dispatchers.Default) {
            println("Receiver started")
            val event = channel.receive()
            println("Received: $event")
            val def = event as CompletableDeferred<String>
            def.complete("SUCCESS")
            println("Completed")
        }

        println("Sending...")
        val def = CompletableDeferred<String>()
        launch(kotlinx.coroutines.Dispatchers.Main) {
            println("Sender sending")
            channel.send(def)
            println("Sender waiting...")
            val result = def.await()
            println("Sender done: $result")
        }

        while (!def.isCompleted) {
            println("Looping...")
            kotlinx.coroutines.delay(100) // Does this hang?
        }
        
        println("Done!")
    }
}
