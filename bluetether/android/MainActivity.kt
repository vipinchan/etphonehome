package dev.bluetether.poc

import android.Manifest
import android.app.Activity
import android.bluetooth.*
import android.content.pm.PackageManager
import android.graphics.*
import android.net.*
import android.os.Bundle
import android.view.*
import android.widget.*
import com.etphonehome.log.Log
import com.etphonehome.protocol.*
import com.etphonehome.relay.*
import com.etphonehome.session.*
import kotlinx.coroutines.*
import java.io.*
import java.net.DatagramSocket
import java.net.Socket
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

// Separate foreground-only MIT companion. No official app package, billing hooks, USB or root service.
class MainActivity : Activity() {
    private val cm by lazy { getSystemService(ConnectivityManager::class.java)!! }
    private val adapter get() = getSystemService(BluetoothManager::class.java)?.adapter
    private val uuid = UUID.fromString("6b1c0f53-4e3a-4d7e-9c5b-455450484f4e")
    private lateinit var peers:Spinner
    private lateinit var routes:Spinner
    private lateinit var state:TextView
    private lateinit var tokenView:TextView
    private lateinit var start:Button
    private lateinit var stop:Button
    private lateinit var refresh:Button
    private var devices=listOf<BluetoothDevice>()
    private var choices=listOf<Choice>()
    @Volatile private var active:Run?=null
    private data class Choice(val display:String,val pin:Network?=null,val probe:Boolean=false)
    private class Run {
        val ended=AtomicBoolean()
        @Volatile var listener:BluetoothServerSocket?=null
        @Volatile var client:BluetoothSocket?=null
        @Volatile var loop:SessionLoop<BluetoothSocket>?=null
        @Volatile var watcher:Job?=null
        fun close(){
            ended.set(true)
            watcher?.cancel()
            loop?.stop()
            runCatching { listener?.close() }
            runCatching { client?.close() }
        }
    }
    private fun dp(x:Int) = (x*resources.displayMetrics.density).toInt()
    private fun allowed() = checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)==PackageManager.PERMISSION_GRANTED
    override fun onCreate(savedInstanceState:Bundle?){
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        Log.sink=Log.Sink { _,_,_,_ -> }; Log.debugEnabled=false
        val root=ScrollView(this)
        root.setBackgroundColor(Color.rgb(245,249,254))
        root.setOnApplyWindowInsetsListener { v,i->
            val x=i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            v.setPadding(x.left,x.top,x.right,x.bottom); i
        }
        val box=LinearLayout(this).apply {orientation=LinearLayout.VERTICAL; setPadding(dp(22),dp(20),dp(22),dp(26))}
        root.addView(box)
        fun label(text:String,size:Float=15f,bold:Boolean=false)=TextView(this).apply {
            this.text=text; textSize=size; setTextColor(if(bold) Color.rgb(15,65,135) else Color.rgb(42,62,85))
            if(bold)setTypeface(null,Typeface.BOLD)
            setPadding(0,dp(9),0,dp(9)); box.addView(this)
        }
        fun button(text:String, action:()->Unit)=Button(this).apply { this.text=text; setOnClickListener { action() }; box.addView(this) }
        label("BlueTether",30f,true)
        label("蓝牙直连测试版  ·  仅在前台运行\n先在系统设置中将手机与 Mac 配对。")
        label("01   已配对的 Mac",16f,true)
        peers=Spinner(this).also {box.addView(it)}
        label("02   允许使用的手机网络",16f,true)
        routes=Spinner(this).also {box.addView(it)}
        label("默认只检测，不访问外网。指定网络失效时停止，不自动换网。仅在管理策略允许时进行联网测试，可能耗用流量。")
        refresh=button("授权并刷新设备与网络"){refresh()}
        start=button("开始蓝牙服务"){launchServer()}
        stop=button("停止并清除口令"){stopServer("已停止。重新启动将生成新口令。")}
        tokenView=label("",20f,true).apply{typeface=Typeface.MONOSPACE}
        state=label("请允许访问附近设备。",16f)
        label("保持此页在前台。切换应用、锁屏或旋转重建页面会停止共享。切勿向他人发送口令。",14f)
        button("开源许可"){val t=assets.open("LICENSES.txt").bufferedReader().use {it.readText()}
            android.app.AlertDialog.Builder(this).setTitle("开源许可").setMessage(t).setPositiveButton("关闭",null).show()}
        setContentView(root)
        setRunning(false)
        if(allowed())refresh()
    }
    private fun setRunning(on:Boolean){
        listOf<View>(peers,routes,refresh).forEach{it.isEnabled=!on}
        start.isEnabled=!on && devices.isNotEmpty() && choices.isNotEmpty()
        stop.isEnabled=on
        if(on)window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
    private fun load(s:Spinner,items:List<String>){
        s.adapter=ArrayAdapter(this,android.R.layout.simple_spinner_dropdown_item,items)
    }
    override fun onRequestPermissionsResult(code:Int,permissions:Array<out String>,results:IntArray){
        super.onRequestPermissionsResult(code,permissions,results)
        if(allowed())refresh() else state.text="附近设备权限未授予，未开启监听。"
    }
    @Suppress("DEPRECATION")
    private fun refresh(){
        if(active!=null)return
        if(!allowed()){requestPermissions(arrayOf(Manifest.permission.BLUETOOTH_CONNECT),51);return}
        try {
            devices=if(adapter?.isEnabled==true)adapter?.bondedDevices?.sortedBy { it.name?:"" }.orEmpty() else emptyList()
            load(peers,devices.map{"${it.name?:"已配对设备"}  ·  …${it.address.takeLast(5)}"})
            val list=mutableListOf(Choice("仅检测 · 禁止外网",probe=true),Choice("手机系统默认网络"))
            for(n in cm.allNetworks){
                val c=cm.getNetworkCapabilities(n)?:continue
                if(!canPin(n))continue
                val kind=when{
                    c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)->"Wi-Fi"
                    c.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)->"蜂窝网络"
                    else->continue
                }
                list+=Choice("仅用 $kind  ·  网络 $n",n)
            }
            choices=list
            load(routes,list.map{it.display})
            state.text=if(devices.isEmpty())"请开启蓝牙，并先在系统设置里配对 Mac。" else "请选择目标 Mac 和出口，再点击开始。"
        } catch(_:Exception){devices=emptyList();state.text="无法读取设备或网络，请检查权限。"}
        setRunning(false)
    }
    private fun canPin(n:Network):Boolean {
        val base=cm.activeNetwork?:return false
        val def=cm.getNetworkCapabilities(base)?:return false
        val c=cm.getNetworkCapabilities(n)?:return false
        fun ok(cap:Int)=c.hasCapability(cap)
        return ServerPolicy.pinAllowed(
            vpn=def.hasTransport(NetworkCapabilities.TRANSPORT_VPN) ||
                !def.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN) || c.hasTransport(NetworkCapabilities.TRANSPORT_VPN),
            validated=ok(NetworkCapabilities.NET_CAPABILITY_VALIDATED) && ok(NetworkCapabilities.NET_CAPABILITY_INTERNET),
            allowed=ok(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED) && ok(NetworkCapabilities.NET_CAPABILITY_NOT_VPN),
            live=ok(NetworkCapabilities.NET_CAPABILITY_NOT_SUSPENDED) && !ok(NetworkCapabilities.NET_CAPABILITY_CAPTIVE_PORTAL))
    }
    private fun stopServer(reason:String){
        val run=active; active=null; run?.close()
        tokenView.text=""; state.text=reason; setRunning(false)
    }
    override fun onStop(){stopServer("已离开前台，服务停止。");super.onStop()}
    private fun launchServer(){
        if(active!=null || !allowed())return
        val remote=devices.getOrNull(peers.selectedItemPosition)?:return
        val choice=choices.getOrNull(routes.selectedItemPosition)?:return
        if(choice.pin!=null && !runCatching{canPin(choice.pin)}.getOrDefault(false)){
            state.text="指定网络已不可用，请刷新。";return
        }
        val run=Run(); active=run;setRunning(true);state.text="正在启动安全 RFCOMM…"
        fun show(s:String)=runOnUiThread {if(active===run)state.text=s}
        fun finishRun(s:String)=runOnUiThread {if(active===run)stopServer(s)}
        thread(name="BlueTether-listen"){
            try {
                val token=ServerPolicy.newToken(SecureRandom())
                val bt=adapter?:error("Bluetooth unavailable")
                check(bt.isEnabled)
                val srv=bt.listenUsingRfcommWithServiceRecord("BlueTether",uuid)
                run.listener=srv
                if(run.ended.get())return@thread
                runOnUiThread {if(active===run)tokenView.text=token.chunked(5).joinToString(" ")}
                show("正在等待已选 Mac。请在 Mac 端输入上方临时口令。")
                val prepare=object:SocketPreparer{
                    private fun outlet():Network?{
                        if(run.ended.get()||choice.probe)throw IOException("network disabled")
                        val n=choice.pin?:return null
                        if(!runCatching{canPin(n)}.getOrDefault(false))throw IOException("network lost")
                        return n
                    }
                    override fun prepareTcp(socket:Socket){outlet()?.bindSocket(socket)}
                    override fun prepareUdp(socket:DatagramSocket){outlet()?.bindSocket(socket)}
                }
                val relay=RelayConfig(localAddress=ipFromString("192.0.2.2"),socketPreparer=prepare,
                    icmpEchoer=IcmpEchoer{_,_->false},maxTcpFlows=128)
                var failed=false
                val loop=SessionLoop<BluetoothSocket>(
                    accept={ if(run.ended.get())null else srv.accept() },
                    session={ sock->
                        run.client=sock
                        if(run.ended.get() || sock.remoteDevice!=remote || remote.bondState!=BluetoothDevice.BOND_BONDED) {
                            sock.close(); throw SecurityException()
                        }
                        failed=false
                        show("蓝牙已连接，正在核验口令…")
                        val options=SessionOptions(peer="Mac",encrypted=true,tokenVerifier={ServerPolicy.auth(token,it)},
                            capabilities=Protocol.CAP_BLUETOOTH,relayConfig=relay,deviceName=if(choice.probe) "BlueTether-Probe" else "BlueTether-Relay",dns=0,
                            admit={if(it.capabilities and Protocol.CAP_BLUETOOTH==0)"Bluetooth required" else null},
                            abortLink={runCatching{sock.close()}})
                        val listener=object:SessionListener {
                            override fun onConnected(info:SessionInfo){show("认证成功 · ${choice.display}")}
                            override fun onStats(stats:SessionSnapshot){show("${choice.display} · ${stats.uptimeSeconds}s\n接收 ${stats.bytesFromDesktop} B   发送 ${stats.bytesToDesktop} B")}
                        }
                        TetherSession(MessageStream(sock.inputStream,sock.outputStream),options,listener).run()
                    },
                    endSession={ run.client=null; if(!failed)show("本次连接已结束，等待已选 Mac 重新连接。") },
                    onSessionError={e->failed=true;show(if(e is SecurityException)"设备或口令不符，已拒绝，继续等待。" else "会话中断，等待重新连接。")}
                )
                run.loop=loop
                runBlocking {
                    val watch=launch(Dispatchers.IO){
                        while(isActive && !run.ended.get()){
                            delay(750)
                            if(choice.pin!=null&&!runCatching{canPin(choice.pin)}.getOrDefault(false)){
                                run.close();finishRun("指定网络失效或网络策略发生变化，已停止。");break
                            }
                        }
                    }
                    run.watcher=watch
                    try{if(!run.ended.get())loop.run()}finally{watch.cancel()}
                }
            }catch(_:Exception){
                finishRun("蓝牙服务不可用，请检查权限、配对、蓝牙开关和网络。")
            }finally{
                run.close();finishRun("服务已停止。")
            }
        }
    }
}
