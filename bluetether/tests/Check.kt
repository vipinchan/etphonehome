package dev.bluetether.poc

import com.etphonehome.protocol.*
import java.io.*
import java.security.SecureRandom

fun main(args:Array<String>) {
    val vectors=File(args[0]).readLines().filter { it.isNotBlank() && !it.startsWith("#") }
    check(vectors.size == 13)
    val bytes=vectors.map { row -> row.substringAfter(' ').chunked(2).map{ it.toInt(16).toByte() }.toByteArray() }
    for (b in bytes) check(Message.fromBytes(b).toBytes().contentEquals(b))
    val split=object:FilterInputStream(ByteArrayInputStream(bytes.fold(byteArrayOf()){ a,b -> a+b })) {
        override fun read(b:ByteArray,off:Int,len:Int) = super.read(b,off,minOf(len,1))
    }
    val stream=MessageStream(split,ByteArrayOutputStream())
    for(b in bytes) check(stream.read().toBytes().contentEquals(b))
    for (bad in listOf(byteArrayOf(1,2,3,0,0),bytes.first().copyOf(7))) {
        check(runCatching {MessageStream(ByteArrayInputStream(bad),ByteArrayOutputStream()).read()}.isFailure)
    }
    val token = ServerPolicy.newToken(SecureRandom())
    check(token.length==20 && ServerPolicy.auth(token,token))
    check(!ServerPolicy.auth(token,null) && !ServerPolicy.auth(token,"") && !ServerPolicy.auth(token,"x".repeat(20)))
    check(!ServerPolicy.auth("", ""))
    for(t in listOf(null,"",token+"A",token)) {
        val req=HandshakeRequest(capabilities=Protocol.CAP_BLUETOOTH, token=t)
        val out=ByteArrayOutputStream()
        val hs=runCatching {ServerHandshake.perform(MessageStream(ByteArrayInputStream(req.toBytes()),out),
            Protocol.CAP_BLUETOOTH,0xc0000202.toInt(),0,{ServerPolicy.auth(token,it)})}
        check(hs.isSuccess == (t==token))
        check((Message.fromBytes(out.toByteArray()) is HandshakeResponse)==(t==token))
    }
    check(!ServerPolicy.pinAllowed(vpn=true, validated=true, allowed=true, live=true))
    check(!ServerPolicy.pinAllowed(false,false,true,true))
    check(!ServerPolicy.pinAllowed(false,true,false,true))
    check(!ServerPolicy.pinAllowed(false,true,true,false))
    check(ServerPolicy.pinAllowed(false,true,true,true))
    println("PASS Kotlin: 13 wire vectors, one-byte reads, concatenation, invalid and truncated, 4 handshakes, token and network constraints")
}
