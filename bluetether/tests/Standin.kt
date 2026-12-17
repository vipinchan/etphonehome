package dev.bluetether.poc

import com.etphonehome.protocol.*
import com.etphonehome.session.*
import com.etphonehome.relay.*
import kotlinx.coroutines.runBlocking
import java.io.File
import java.net.InetAddress
import java.net.ServerSocket

// Host-only protocol test. Never packaged in the APK; binds only to local loopback.
fun main(args:Array<String>) {
  val token="TESTNOTREAL23456789X"
  check(token.length==20)
  ServerSocket(0,2,InetAddress.getByName("127.0.0.1")).use { server ->
    server.soTimeout=20000
    File(args[0]).writeText(server.localPort.toString())
    repeat(2) { i ->
      server.accept().use { socket ->
        socket.soTimeout=10000
        val result=runCatching {
            runBlocking {
                TetherSession(MessageStream(socket.getInputStream(),socket.getOutputStream()),
                   SessionOptions(peer="local-test",encrypted=false,tokenVerifier={ServerPolicy.auth(token,it)},
                      capabilities=Protocol.CAP_BLUETOOTH, relayConfig=RelayConfig(localAddress=ipFromString("192.0.2.2")),
                      abortLink={socket.close()},deviceName="BlueTether",dns=0)).run()
            }
        }
        if(i==0) check(result.exceptionOrNull() is SecurityException) else check(result.isSuccess){result.exceptionOrNull().toString()}
      }
    }
  }
  println("PASS JVM session: rejected invalid credentials and served authenticated loopback session")
}
