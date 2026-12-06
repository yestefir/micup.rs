# micup.rs

[micup.go](https://github.com/yestefir/micup.go) ve [micup.ts](https://github.com/yestefir/micup.ts) ile aynı Micup protokolünü kullanan asenkron Rust bot kütüphanesi. [English README](README.md)

`micup` crate’i uç nokta keşfi, bot kimlik doğrulamalı JSON REST ve kalp atışı, yeniden bağlanma, oturum sürdürme destekli Gateway oturumları sunar. Mesaj, kullanıcı, uygulama, komut ve etkileşim modelleri hazır gelir. Diğer REST rotalarını `RestClient::request` ile çağırabilir, Gateway olaylarını kendi Serde tiplerinize çözebilirsiniz.

## Başlangıç

Uygulamanızın bağımlılıklarına `micup = { package = "micup-rs", version = "0.1.0" }` ekleyin. Rust kodunda crate adı `micup` olarak kalır. `MICUP_BOT_TOKEN` ortam değişkenini ayarladıktan sonra bu dizinde örneği çalıştırın. Bot, `!ping` mesajına `pong` yanıtı verir.

```sh
cargo run --example ping
```

Slash komutunu denemek için `MICUP_GUILD_ID` değişkenini de ayarlayıp aşağıdaki örneği çalıştırın. Bot sunucuya `/ping` komutunu kaydeder. Her iki örnek de Ctrl+C ile kapanır.

```sh
cargo run --example slash_ping
```

Bir olay işleyicisi hata döndürürse Gateway yeniden bağlanır ve işlenmemiş ilk olaydan devam eder. Yan etkisi olan işlemleri yazarken aynı olayın tekrar gelebileceğini hesaba katın. Tüm shard’ları tek süreçte çalıştırmak için `MicupClient::new_shard_manager` kullanın. Tek bir shard çalıştırırken sıfır tabanlı kimliği ve toplam shard sayısını `SessionOptions::shard` ile verin.

Birden fazla süreç için `MicupClient::new_shard_manager_with_options` metoduna `ShardManagerOptions` verin. `shard_count` tüm süreçlerdeki toplam sayıdır. `shard_ids`, bu sürecin çalıştıracağı sıfır tabanlı kimliklerdir. `identify_interval` varsayılan olarak beş saniyedir. Aynı istemci farklı aralıklara sahip oturumları sıraya alırken iki aralıktan uzun olanı uygular.

`ShardManager`, ses işlemlerini, üye sorgularını, sunucu sayımlarını ve abonelikleri sunucu kimliğine göre yönlendirir. Sahip shard başka bir süreçte çalışıyorsa `Error::ShardNotOwned` döner. Sunucu sayımı istekleri shard başına en fazla 100 kimlik içeren gruplara bölünür.

`SessionOptions::compress` çift yönlü Zstandard sıkıştırmasını açar. `Session::sender` ile sunucu ve kanal üye sayılarını isteyebilir, üye listesi alabilir, abonelik açabilir ve Gateway komutları gönderebilirsiniz.

`Session::run_once` ve `MicupClient::gateway` tek bir WebSocket bağlantısı çalıştırır. Aynı `Session` yeniden çalıştırıldığında son işlenen sıra numarasından devam edebilir. Micup oturumu geçersiz kılarsa SDK önbelleği temizler, bekleyen işleri iptal eder ve aynı bağlantıda yeni bir IDENTIFY gönderir. Sonraki READY olayından sonra `Session::sender` ile yeni bir gönderici alın.

IDENTIFY işlemlerini süreçler arasında koordine etmek için `SessionOptions::before_identify` alanına `gateway::BeforeIdentify::new` ile bir kanca verin. Kanca, oturum geçersiz kılındıktan sonraki denemeler dahil her yeni IDENTIFY öncesinde shard bilgisini alır. RESUME sırasında çalışmaz.

`Session::resolve_guild` ve `ShardManager::resolve_guild`, kanalın bağlı olduğu sunucuyu Gateway önbelleğinden veya REST API’sinden bulur. Shard yöneticisi kanalı, sunucunun bağlı olduğu shard’da önbelleğe alır.

Gateway işlem kodları `gateway::OP_*`, kapanış kodları `gateway::close_code` altında bulunur. `SessionOptions::flags` alanına `GatewayFlags::bits()` ile adlandırılmış bayrakları verebilirsiniz.

İşleyiciler varsayılan olarak sırayla çalışır. Aynı shard’daki işleyicilerin eşzamanlı çalışması için `SessionOptions::dispatch` alanına `gateway::DispatchMode::Concurrent { max_in_flight }` verin. `max_in_flight`, shard başına sıfırdan büyük işleyici sınırıdır. Bağlantı yeniden kurulduğunda, işlenmemiş bir olaydan sonra tamamlanan olaylar tekrar gelebilir.

`Session::state` sunucu, kanal, konu, rol, üye ve ses durumlarını olay işleyicisi çalışmadan önce günceller. Önbellekten rol hiyerarşisini ve kanalda geçerli izinleri sorgulayabilirsiniz.

Standart olayları `events::MESSAGE_CREATE.decode(&event)` gibi tipli sabitlerle çözebilirsiniz. İşleyicileri `events::EventMux::on` ile kaydedip `Session::run` çağrısına `|event| mux.handle(event)` verin. Özel olay adları için `EventMux::on_raw` kullanın.

`EventMux` kopyaları aynı abonelikleri paylaşır. `once` ve `once_raw` bir kez çalışır. `on_any` tüm olay adlarını dinler. Uygulama istemcisindeki `on_message`, `on_guild`, `on_member` ve `on_resource` REST işlemlerine erişebilen nesneler sunar.

`Session::lifecycle_events` hazır olma, oturum sürdürme, geçersiz kılma ve bağlantı kesilmesini bildirir. `Session::latency` son onaylanan kalp atışının gidiş dönüş süresini ölçer. Yeniden bağlanma aralığı `SessionOptions::reconnect` ile ayarlanabilir.

`Error::gateway_close_code` ve `Error::gateway_close_reason` Gateway kapanış ayrıntılarını verir. `is_fatal_gateway_close` ve `resets_gateway_session` diğer SDK’larla aynı yeniden bağlanma sınıflandırmasını sunar.

`GatewayState` sunucu, üye, rol, kanal, konu, emoji, çıkartma ve ses anlık görüntülerini; sahiplik, kullanılabilirlik ve önbellek sayaçlarını sunar. Geçici olarak kullanılamayan sunucular `guild` çağrısında `None` döndürür; durumu `guild_unavailable` ile sorgulayabilirsiniz.

`Session::gateway_errors` Gateway hata paketlerini iletir. `GatewayError::code` ve `GatewayError::message` hata kodunu ve mesajını okur. Ek alanlara `data` üzerinden erişilebilir.

`MicupClientOptions` veya `ClientOptions` üzerinden bir `Logger` vererek oturum olaylarını ve izin uyarılarını alabilirsiniz. `HandlerErrors::Report`, işleyici hatasını bildirir ve diğer dinleyicileri çalıştırmaya devam eder.

Kolay istemcide etkileşim rotası hata verdiğinde varsayılan olarak gizli bir yanıt gönderilir. `ClientOptions::error_reply` alanını `ErrorReply::Disabled`, `ErrorReply::Text` veya `ErrorReply::Handler` ile ayarlayabilirsiniz. Varsayılan metin varsa katalogdaki `error.generic` çevirisini kullanır.

Açılışta komut eşitleme varsayılan olarak 15 saniyeye kadar istemcinin hazır olmasını bekler. Süreyi `ClientOptions::ready_timeout` ile değiştirebilir, komutları çevirmeyi kapatmak için `localize_commands` alanını `false` yapabilirsiniz.

Sunucu üyelerinin tam listesini arka planda almak için `SessionOptions::track_members` seçeneğini açın. `Session::member_inventories` ve `ShardManager::member_inventories` üye kimliklerini, bot bilgisini ve sunucunun erişilebilirliğini döndürür. `complete` alanı REST sayfalamasının tamamlandığını gösterir.

`send_message_with_files` ile multipart mesaj gönderebilir, `upload_attachment` ile dosyayı imzalı adreslere aktarıp `MessageBody::uploads` listesine ekleyebilirsiniz. Mesaj sayfalama, arama, iletme, sabitleme ve tepki işlemleri de desteklenir.

Komutları listeleyebilir, düzenleyebilir ve topluca değiştirebilirsiniz. Etkileşim yardımcıları yanıt, bileşen güncelleme, otomatik tamamlama, modal ve takip mesajlarını kapsar. Kullanıcı profili düzenlemek için kullanıcı token’ıyla `MicupUserSession` kullanılır.

İletilen mesajların kaynağına `message_reference`, tipli anlık görüntülerine `message_snapshots` üzerinden erişebilirsiniz. Süresi dolmuş ekler bağlantısız gelebildiği için `MessageAttachment::url` isteğe bağlıdır. `MessageBody::nonce` alanına `Some("request-42".into())` veya `Some(42u64.into())` gibi bir metin ya da sayı verebilirsiniz.

Bir rolün simgesini kopyalamak için `create_role_with_options` ile `RoleCreate::icon_source_role_id` kullanın. Sabitlenme konumunu `RoleEdit::hoist_position` ve `Patch` ile ayarlayabilir veya temizleyebilirsiniz.

Denetim kayıtlarını `model::audit_action` sabitleriyle filtreleyebilirsiniz. REST ve Gateway, denetim kaydı seçenekleri için aynı tipi kullanır. REST yanıtındaki webhook özetleri de tiplidir.

Forum ayarları için `model::auto_archive_duration`, `forum_layout`, `forum_sort_order` ve `forum_tag_match` sabitlerini kullanabilirsiniz. `ChannelEdit` içindeki varsayılan arşiv süresi, yavaş mod, görünüm ve etiket eşleşmesi alanları `Patch::Set` ile ayarlanır, `Patch::Clear` ile açıkça temizlenir. TypeScript SDK’sındaki ortak istek sınırları `model::limits` altında bulunur.

Komut yollarını, bileşen ve modal kimliklerini `events::InteractionRouter` ile kaydedip `EventMux::route_interactions` ile bağlayın. Sondaki `*`, önek eşleştirmesi yapar. `RestClient::interaction` yanıt durumunu takip eder ve ilk yanıtı düzenleme, silme veya takip mesajı gönderme işlemlerini sunar.

`model::locale::MessageCatalog` etkileşimin veya sunucunun diline göre mesaj seçer. Komut tanımlarına, iç içe seçeneklere ve seçim etiketlerine çeviri ekleyebilir.

Buton ve seçim menülerini `model::components::ActionRow` ile oluşturup `MessageBody::with_components` ile mesaja ekleyin. Tipli metin alanlarıyla modal oluşturmak için `Modal::new` kullanın.

`model::embeds::EmbedBuilder` ile embed oluşturup `MessageBody::with_embeds` ile mesaja ekleyin. `with_allowed_mentions(AllowedMentions::default())` etiketlemeyi açıkça kapatır.

`events::safe_handler` ile olay işleyicisine süre sınırı koyabilir ve hangi hatalarda olayın yeniden işleneceğini seçebilirsiniz. `EventMux::on_guild_tag_change` sunucu etiketi değişikliklerini ve kaldırılmasını izler. `events::background`, bağımsız işleri isteğe bağlı süre sınırıyla çalıştırır.

Sunucu ayarları, roller, üyeler, yasaklar ve denetim kayıtları REST üzerinden yönetilebilir. Kanal izinlerini, davetleri, konuları ve forum gönderilerini de aynı istemciyle yönetebilirsiniz.

`RestClient` webhook, emoji, çıkartma ve sunucu keşfi işlemlerini destekler. `MicupClient::bot_invite_url`, `MicupClient::invite_url` ve `MicupClient::media` keşfedilen uç noktaları kullanarak OAuth, davet ve CDN adreslerini oluşturur.

## Uygulama istemcisi

`easy::Client` REST istemcisini, tipli olay işleyicilerini ve Gateway shard’larını birleştirir. İşleyicileri `events`, `command`, `autocomplete`, `component` veya `modal` ile kaydedip `Client::run` çağrısını bekleyin. `Client::stop` veya `run` future’ını düşürmek oturumu kapatır. `await_interaction`, filtreye uyan etkileşimi isteğe bağlı bir süre sınırıyla bekler.

`Client::wait_until_ready` yapılandırılan tüm shard’ları bekler. Açılışta komut eşitlemek için `ClientOptions::register_on_start` ayarlanabilir. `Client::resources`, REST işlemlerine bağlı kullanıcı, sunucu, kanal, üye, mesaj ve tepki nesneleri sunar. Örneğin `resources.fetch_channel(id).await?` ile kanalı alıp `channel.send(&body).await?` ile mesaj gönderebilirsiniz.

`Client::paginator` bir komut işleyicisine taşınabilir. Sayfaları asenkron olarak yükler, gezinme butonlarını işler ve erişimi komutu başlatan kullanıcıyla sınırlayabilir. Zaman aşımında veya iptalde butonları devre dışı bırakır.

`define_command` ve `register_commands` ile komutları sunucu düzeyinde veya genel olarak eşitleyin. Yerel tanımlarda bulunmayan komutları silmek için `CommandSyncOptions::prune` seçeneğini açın. `set_status` ve `set_custom_status` durum değişikliklerini shard’larda yayımlar. Başlangıçtan önce ayarlanan durum IDENTIFY paketine eklenir.

`SlashCommand`, `Subcommand` ve `SubcommandGroup` komut tanımını doğrular ve zorunlu seçenekleri önce sıralar.

REST deneme sayısını ve tekrarlayan retlerin sınırını `connect_with_rest_options` veya `ClientOptions::rest` üzerinden ayarlayabilirsiniz. Farklı hız sınırı gruplarındaki istekler paralel ilerleyebilir.

Yeni bir DM kanalı açılırken `NEW_DM_RATE_LIMITED` hatası alınabilir. `send_dm`, yeniden deneme süresini API hatasında korur ve süre 30 saniyeyi aşıyorsa hemen döner. `SPAM_BLOCKED` hatası yeniden denenmez. Kota ve spam eşiği Micup tarafından belirlenir.

## Klasör düzeni

- `src/gateway/` bağlantı, oturum, protokol, komut ve istek takibini içerir.
- `src/easy/` uygulama yaşam döngüsünü, komut eşitlemesini ve etkileşim işleyicilerini birleştirir.
- `src/events/` olay kataloğunu, olay veri tiplerini ve işleyici yönlendirmesini içerir.
- `src/model/` REST ve Gateway’in ortak veri tiplerini içerir.
- Sunucu özelliklerinin ve kanal türlerinin sabitleri `model::guild_feature` ve `model::channel_type` altında bulunur. Sunucu emoji ve çıkartma listeleri REST ve Gateway olaylarıyla aynı tipleri kullanır. Modelle tanımlanmayan alanlara `extra` üzerinden erişilebilir.
- Doğrulama seviyesi ve katılım kaynağı gibi sayısal protokol değerleri `model::constants` altında gruplanır. Kullanıcı, üye profili ve sistem kanalı bayrakları bilinmeyen bitleri koruyan tipli erişimciler sunar.
- `src/rest/` HTTP taşımasını ve hız sınırlarını kaynak modüllerinden ayırır. Mesaj, sunucu, üye ve konu işlemlerinin alt modülleri vardır.
- `src/state/` Gateway olaylarını önbelleğe uygular ve önbellek sorgularını sunar.
- `src/voice/` LiveKit odasını, FFmpeg kaynağını, PCM oynatıcıyı ve bağlantı yaşam döngüsünü içerir.
- `tests/protocol/` yerel HTTP ve WebSocket üzerinden protokolü sınar.

## Ses yayını

Gateway ses katılımı çekirdekte bulunur. LiveKit yayını için `voice` Cargo özelliğini açın. `VoiceConnection` geçerli ses yetkisini alır, LiveKit odasını açar ve Micup yeni bir yetki gönderdiğinde odayı değiştirir. Oynatıcı dosya, HTTP(S) adresi, kodlanmış akış ve 48 kHz stereo PCM kabul eder. FFmpeg dosya ve kodlanmış kaynakları çözer. Ham PCM doğrudan oynatıcıya verilebilir.

Ses panosu, bildirim sesleri, sahne kontrolleri, skor panosu, oda efektleri ve turnuvalar `RestClient` üzerinden yönetilebilir. `play_soundboard_in_voice`, Gateway oturumunu ve o oturumun geçerli ses yetkisini kullanır.

`MICUP_BOT_TOKEN`, `MICUP_GUILD_ID` ve `MICUP_VOICE_CHANNEL_ID` ayarlıyken örneği çalıştırın.

```sh
cargo run --features voice --example voice_play -- ./song.mp3
```

Windows MSVC’de LiveKit’in WebRTC kütüphanesi statik C çalışma zamanı ile bağlanır. Bu deponun Cargo ayarı gerekli bayrağı ekler. Başka bir uygulama bu crate’i bağımlılık olarak aldığında kendi çalışma alanı yapılandırmasına LiveKit’in platform bayraklarını eklemelidir. [LiveKit Rust SDK Cargo ayarları](https://github.com/livekit/rust-sdks/blob/main/.cargo/config.toml)

Salt okunur kimlik, uygulama, sunucu, kanal, rol, üye ve Gateway kontrolleri için `MICUP_TEST_BOT_TOKEN` ile açıkça belirtilmiş `MICUP_TEST_ORIGIN` ayarlayıp `cargo run --example live_smoke` çalıştırın. Belirli bir sunucuyu seçmek için `MICUP_TEST_GUILD_ID`, isteğe bağlı kullanıcı kimliği kontrolü için `MICUP_TEST_USER_TOKEN` ekleyin. Örneğin varsayılan origin’i yoktur ve sunucu verisini değiştirmez.

Rust modelleri, REST istemcisi, Gateway, kolay istemci ve isteğe bağlı ses yayını Micup protokol tiplerini ve sabitlerini birlikte kullanır.

## Lisans

[MIT](LICENSE)
