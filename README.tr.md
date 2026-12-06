# micup.rs

[micup.go](https://github.com/yestefir/micup.go) ve [micup.ts](https://github.com/yestefir/micup.ts) ile aynı Micup protokolünü kullanan asenkron Rust bot kütüphanesi. [English README](README.md)

`micup` crate’i uç nokta keşfi, bot kimlik doğrulamalı JSON REST ve kalp atışı, yeniden bağlanma, oturum sürdürme destekli Gateway oturumları sunar. Mesaj, kullanıcı, uygulama, komut ve etkileşim modelleri hazır gelir. Diğer REST rotalarını `RestClient::request` ile çağırabilir, Gateway olaylarını kendi Serde tiplerinize çözebilirsiniz.

## Başlangıç

Uygulamanızın bağımlılıklarına `micup = { path = "../micup.rs" }` ekleyin. `MICUP_BOT_TOKEN` ortam değişkenini ayarladıktan sonra bu dizinde örneği çalıştırın. Bot, `!ping` mesajına `pong` yanıtı verir.

```sh
cargo run --example ping
```

Slash komutunu denemek için `MICUP_GUILD_ID` değişkenini de ayarlayıp aşağıdaki örneği çalıştırın. Bot sunucuya `/ping` komutunu kaydeder. Her iki örnek de Ctrl+C ile kapanır.

```sh
cargo run --example slash_ping
```

Bir olay işleyicisi hata döndürürse oturum, başarıyla işlenen son sıra numarasından devam eder. Yan etkisi olan işlemleri yazarken aynı olayın tekrar gelebileceğini hesaba katın. Tüm shard’ları tek süreçte çalıştırmak için `MicupClient::new_shard_manager` kullanın. Tek bir shard çalıştırırken sıfır tabanlı kimliği ve toplam shard sayısını `SessionOptions::shard` ile verin.

İlk sürüm temel bot akışını kapsar. LiveKit ses, Gateway sıkıştırması, durum önbelleği, multipart yükleme ve tüm uç noktalar için tipli REST metotları sonraki kapsamda yer alır.

## Lisans

[MIT](LICENSE)
