<?php

declare(strict_types=1);

/**
 * Generates conformance/fixtures/*.json from laravel-notification-channels/telegram 8.0.0.
 *
 * Uses a Guzzle MockHandler (never touches the network) and a synthetic bot token.
 * Intercepts unqualified `sleep()` inside `NotificationChannels\Telegram` so chunking
 * and 429 retry schedules are captured deterministically without waiting.
 */

namespace NotificationChannels\Telegram {
    function sleep(int $seconds): int
    {
        $GLOBALS['__telegram_sleeps'][] = $seconds;

        return 0;
    }
}

namespace {
    use GuzzleHttp\Client as HttpClient;
    use GuzzleHttp\Handler\MockHandler;
    use GuzzleHttp\HandlerStack;
    use GuzzleHttp\Middleware;
    use GuzzleHttp\Psr7\Response;
    use GuzzleHttp\Psr7\Utils;
    use Illuminate\Container\Container;
    use Illuminate\Events\Dispatcher;
    use Illuminate\Notifications\Events\NotificationFailed;
    use Illuminate\Notifications\Notification;
    use NotificationChannels\Telegram\Enums\FileType;
    use NotificationChannels\Telegram\Enums\ParseMode;
    use NotificationChannels\Telegram\Exceptions\CouldNotSendNotification;
    use NotificationChannels\Telegram\Telegram;
    use NotificationChannels\Telegram\TelegramChannel;
    use NotificationChannels\Telegram\TelegramContact;
    use NotificationChannels\Telegram\TelegramDice;
    use NotificationChannels\Telegram\TelegramFile;
    use NotificationChannels\Telegram\TelegramLocation;
    use NotificationChannels\Telegram\TelegramMediaGroup;
    use NotificationChannels\Telegram\TelegramMessage;
    use NotificationChannels\Telegram\TelegramPoll;
    use NotificationChannels\Telegram\TelegramRichMessage;
    use NotificationChannels\Telegram\TelegramRichMessageDraft;
    use NotificationChannels\Telegram\TelegramUpdates;
    use NotificationChannels\Telegram\TelegramVenue;
    use Psr\Http\Message\StreamInterface;

    require __DIR__.'/vendor/autoload.php';

    if (! function_exists('app')) {
        function app(?string $abstract = null): mixed
        {
            $container = Container::getInstance();

            return $abstract === null ? $container : $container->make($abstract);
        }
    }

    const SYNTHETIC_TOKEN = '123456:SYNTHETIC-TEST-TOKEN';

    $container = new Container;
    Container::setInstance($container);
    $defaultTelegram = new Telegram(SYNTHETIC_TOKEN);
    $container->instance(Telegram::class, $defaultTelegram);

    /**
     * @param  list<Response|\Throwable>  $responses
     * @return array{telegram: Telegram, history: array<int, array<string, mixed>>}
     */
    function makeMockTelegram(array $responses, ?string $token = SYNTHETIC_TOKEN, ?string $baseUri = null): array
    {
        $history = [];
        $mock = new MockHandler($responses);
        $stack = HandlerStack::create($mock);
        $stack->push(Middleware::history($history));
        $http = new HttpClient(['handler' => $stack]);
        $telegram = new Telegram($token, $http, $baseUri);

        return ['telegram' => $telegram, 'history' => &$history];
    }

    /**
     * @param  array<string, mixed>  $tx
     * @return array<string, mixed>
     */
    function normalizeTransaction(array $tx): array
    {
        $req = $tx['request'];
        $uri = (string) $req->getUri();
        $contentType = $req->getHeaderLine('Content-Type');
        $body = (string) $req->getBody();

        $out = [
            'method' => $req->getMethod(),
            'uri' => $uri,
            'content_type_kind' => str_starts_with($contentType, 'multipart/form-data')
                ? 'multipart/form-data'
                : $contentType,
        ];

        if (str_starts_with($contentType, 'application/x-www-form-urlencoded')) {
            parse_str($body, $parsed);
            $out['form'] = $parsed;
            $out['raw_body'] = $body;
        } elseif (str_starts_with($contentType, 'multipart/form-data')) {
            if (preg_match('/boundary=([^\s;]+)/', $contentType, $m) === 1) {
                $boundary = $m[1];
                $rawParts = explode('--'.$boundary, $body);
                $parts = [];
                foreach ($rawParts as $part) {
                    $part = ltrim($part, "\r\n");
                    if ($part === '' || str_starts_with($part, '--')) {
                        continue;
                    }
                    $split = explode("\r\n\r\n", $part, 2);
                    if (count($split) !== 2) {
                        continue;
                    }
                    [$headersRaw, $content] = $split;
                    $content = preg_replace('/\r\n$/', '', $content);
                    $name = null;
                    $filename = null;
                    if (preg_match('/name="([^"]+)"/', $headersRaw, $nm) === 1) {
                        $name = $nm[1];
                    }
                    if (preg_match('/filename="([^"]+)"/', $headersRaw, $fm) === 1) {
                        $filename = $fm[1];
                    }
                    $entry = ['name' => $name, 'contents' => $content];
                    if ($filename !== null) {
                        $entry['filename'] = $filename;
                    }
                    $parts[] = $entry;
                }
                $out['multipart'] = $parts;
            }
        } else {
            $out['raw_body'] = $body;
        }

        return $out;
    }

    /**
     * Normalize multipart arrays containing StreamInterface objects into plain JSON-safe arrays.
     *
     * @param  array<mixed>  $value
     * @return array<mixed>
     */
    function normalizePayload(array $value): array
    {
        $out = [];
        foreach ($value as $k => $v) {
            if ($v instanceof StreamInterface) {
                $out[$k] = (string) $v;
            } elseif (is_array($v)) {
                $out[$k] = normalizePayload($v);
            } else {
                $out[$k] = $v;
            }
        }

        return $out;
    }

    /**
     * @return array{ok: true, value: mixed}|array{ok: false, exception: string, message: string}
     */
    function capture(callable $fn): array
    {
        try {
            $value = $fn();

            return ['ok' => true, 'value' => is_array($value) ? normalizePayload($value) : $value];
        } catch (\Throwable $e) {
            return [
                'ok' => false,
                'exception' => $e::class,
                'message' => $e->getMessage(),
            ];
        }
    }

    function resetSleeps(): void
    {
        $GLOBALS['__telegram_sleeps'] = [];
    }

    /**
     * @return list<int>
     */
    function takeSleeps(): array
    {
        $sleeps = $GLOBALS['__telegram_sleeps'] ?? [];
        $GLOBALS['__telegram_sleeps'] = [];

        return $sleeps;
    }

    $fixturesDir = dirname(__DIR__).'/fixtures';
    if (! is_dir($fixturesDir)) {
        mkdir($fixturesDir, 0o755, true);
    }

    // Create a deterministic sample file for local file upload cases (deleted after generation).
    $sampleFile = sys_get_temp_dir().'/telegram-conformance-sample.txt';
    file_put_contents($sampleFile, 'Sample file bytes for Telegram parity');

    // -------------------------------------------------------------------------
    // 1. Enums
    // -------------------------------------------------------------------------
    $enumCases = [
        [
            'id' => 'enum:parse-mode:cases',
            'cases' => array_map(
                static fn (ParseMode $m): array => ['name' => $m->name, 'value' => $m->value],
                ParseMode::cases()
            ),
        ],
        [
            'id' => 'enum:file-type:cases',
            'cases' => array_map(
                static fn (FileType $t): array => ['name' => $t->name, 'value' => $t->value],
                FileType::cases()
            ),
            'to_array' => FileType::toArray(),
        ],
    ];

    // -------------------------------------------------------------------------
    // 2. Shared logic (HasSharedLogic)
    // -------------------------------------------------------------------------
    $sharedCases = [
        [
            'id' => 'shared:to:int',
            'payload' => TelegramMessage::create('Hi')->to(12345)->toArray(),
            'to_not_given' => TelegramMessage::create('Hi')->to(12345)->toNotGiven(),
        ],
        [
            'id' => 'shared:to:string',
            'payload' => TelegramMessage::create('Hi')->to('@my_channel')->toArray(),
            'to_not_given' => TelegramMessage::create('Hi')->to('@my_channel')->toNotGiven(),
        ],
        [
            'id' => 'shared:to:not-given',
            'payload' => TelegramMessage::create('Hi')->toArray(),
            'to_not_given' => TelegramMessage::create('Hi')->toNotGiven(),
        ],
        [
            'id' => 'shared:parse-mode:enum-html',
            'payload' => TelegramMessage::create('<b>Hi</b>')->parseMode(ParseMode::HTML)->toArray(),
        ],
        [
            'id' => 'shared:parse-mode:enum-markdown-v2',
            'payload' => TelegramMessage::create('Hi')->parseMode(ParseMode::MarkdownV2)->toArray(),
        ],
        [
            'id' => 'shared:parse-mode:string',
            'payload' => TelegramMessage::create('Hi')->parseMode('HTML')->toArray(),
        ],
        [
            'id' => 'shared:normal',
            'payload' => TelegramMessage::create('Plain')->normal()->toArray(),
        ],
        [
            'id' => 'shared:keyboard:default',
            'payload' => TelegramMessage::create('Pick')->keyboard('Option A')->toArray(),
        ],
        [
            'id' => 'shared:keyboard:contact-and-location',
            'payload' => TelegramMessage::create('Share')
                ->keyboard('Phone', 2, true, false)
                ->keyboard('Where', 2, false, true)
                ->keyboard('Third', 2)
                ->toArray(),
        ],
        [
            'id' => 'shared:keyboard:zero-columns-clamped',
            'payload' => TelegramMessage::create('Clamp')
                ->keyboard('One', 0)
                ->keyboard('Two', -3)
                ->toArray(),
        ],
        [
            'id' => 'shared:button:url-default',
            'payload' => TelegramMessage::create('Open')
                ->button('Laravel', 'https://laravel.com')
                ->toArray(),
        ],
        [
            'id' => 'shared:button:url-styled-and-emoji',
            'payload' => TelegramMessage::create('Open')
                ->button('Delete', 'https://example.com', 1, 'danger', '5368324170671202286')
                ->toArray(),
        ],
        [
            'id' => 'shared:button:callback-and-columns',
            'payload' => TelegramMessage::create('Choose')
                ->buttonWithCallback('Confirm', 'confirm_action', 2, 'success')
                ->buttonWithCallback('Info', 'info_action', 2, 'primary', '5368324170671202286')
                ->buttonWithCallback('Cancel', 'cancel_action', 2)
                ->toArray(),
        ],
        [
            'id' => 'shared:button:web-app',
            'payload' => TelegramMessage::create('App')
                ->buttonWithWebApp('Launch', 'https://app.example.com', 1, 'primary', '12345')
                ->toArray(),
        ],
        [
            'id' => 'shared:button:disabled',
            'payload' => TelegramMessage::create('Wait')
                ->disabledButton('Unavailable', 2, 'danger', '99999')
                ->toArray(),
        ],
        [
            'id' => 'shared:button:zero-columns-clamped',
            'payload' => TelegramMessage::create('Clamp')
                ->button('A', 'https://a.example', 0)
                ->button('B', 'https://b.example', -2)
                ->toArray(),
        ],
        [
            'id' => 'shared:force-reply:after-inline-buttons',
            'payload' => TelegramMessage::create('Reply')
                ->button('Docs', 'https://example.com')
                ->forceReply()
                ->toArray(),
        ],
        [
            'id' => 'shared:force-reply:before-keyboard',
            'payload' => TelegramMessage::create('Reply')
                ->forceReply(true)
                ->keyboard('Yes')
                ->toArray(),
        ],
        [
            'id' => 'shared:force-reply:false',
            'payload' => TelegramMessage::create('Reply')
                ->button('Docs', 'https://example.com')
                ->forceReply(false)
                ->toArray(),
        ],
        [
            'id' => 'shared:force-reply:without-markup',
            'payload' => TelegramMessage::create('Reply')
                ->forceReply()
                ->toArray(),
        ],
        [
            'id' => 'shared:force-reply:non-button-markup',
            'payload' => TelegramMessage::create('Reply')
                ->keyboardMarkup(['remove_keyboard' => true])
                ->forceReply()
                ->toArray(),
        ],
        [
            'id' => 'shared:send-options:all',
            'payload' => TelegramMessage::create('Options')
                ->to(12345)
                ->disableNotification()
                ->businessConnectionId('biz-123')
                ->messageThreadId(10)
                ->directMessagesTopicId(11)
                ->protectContent()
                ->allowPaidBroadcast()
                ->messageEffectId('effect-123')
                ->replyParameters(['message_id' => 99])
                ->suggestedPostParameters(['price' => 100])
                ->toArray(),
        ],
        [
            'id' => 'shared:ephemeral:merged',
            'payload' => TelegramMessage::create('Secret')
                ->ephemeralMessageParameters(['custom' => 1])
                ->receiverUserId(42)
                ->callbackQueryId('cbq-7')
                ->replaceCallbackQueryMessage()
                ->toArray(),
        ],
        [
            'id' => 'shared:options:merge',
            'payload' => TelegramMessage::create('Hello')
                ->to(12345)
                ->options(['disable_web_page_preview' => true, 'foo' => 'bar'])
                ->toArray(),
        ],
        [
            'id' => 'shared:token:state',
            'without_token' => TelegramMessage::create('Hi')->hasToken(),
            'with_token' => TelegramMessage::create('Hi')->token('custom-tok')->hasToken(),
        ],
        [
            'id' => 'shared:send-when:conditions',
            'default' => TelegramMessage::create('Hi')->canSend(),
            'bool_true' => TelegramMessage::create('Hi')->sendWhen(true)->canSend(),
            'bool_false' => TelegramMessage::create('Hi')->sendWhen(false)->canSend(),
            'closure_true' => TelegramMessage::create('Hi')->sendWhen(fn () => true)->canSend(),
            'closure_false' => TelegramMessage::create('Hi')->sendWhen(fn () => false)->canSend(),
        ],
        [
            'id' => 'shared:conditionable:when',
            'payload' => TelegramMessage::create('Hello')
                ->when(true, fn ($m) => $m->button('One', 'https://one.example'))
                ->when(false, fn ($m) => $m->button('Two', 'https://two.example'))
                ->toArray(),
        ],
    ];

    // -------------------------------------------------------------------------
    // 3. TelegramMessage (text, escaping, entities, chunking)
    // -------------------------------------------------------------------------
    $chunkCase = function (string $id, string $text, int $limit, bool $withButton = false): array {
        resetSleeps();
        $sent = [];
        $mock = makeMockTelegram(array_map(
            static fn (): Response => new Response(200, [], '{"ok":true,"result":{"message_id":1}}'),
            range(1, 20)
        ));
        $msg = new TelegramMessage($text);
        $msg->telegram = $mock['telegram'];
        $msg->to(12345)->chunk($limit);
        if ($withButton) {
            $msg->button('Laravel', 'https://laravel.com');
        }
        $msg->send();
        $sleeps = takeSleeps();
        foreach ($mock['history'] as $tx) {
            $norm = normalizeTransaction($tx);
            $sent[] = $norm['form'];
        }

        return [
            'id' => $id,
            'text' => $text,
            'limit' => $limit,
            'with_button' => $withButton,
            'chunks' => array_map(static fn (array $f): string => (string) $f['text'], $sent),
            'payloads' => $sent,
            'sleeps' => $sleeps,
        ];
    };

    $messageCases = [
        [
            'id' => 'message:create:empty',
            'payload' => TelegramMessage::create()->toArray(),
        ],
        [
            'id' => 'message:create:content',
            'payload' => TelegramMessage::create('Hello world!')->toArray(),
        ],
        [
            'id' => 'message:content:with-limit',
            'payload' => TelegramMessage::create()->content('Hello', 10)->toArray(),
            'chunk_size' => TelegramMessage::create()->content('Hello', 10)->chunkSize,
            'should_chunk' => TelegramMessage::create()->content('Hello', 10)->shouldChunk(),
        ],
        [
            'id' => 'message:line-and-line-if',
            'payload' => TelegramMessage::create()
                ->line('First line')
                ->lineIf(true, 'Second line')
                ->lineIf(false, 'Skipped line')
                ->line('Third line')
                ->toArray(),
        ],
        [
            'id' => 'message:escaped-line:markdown-legacy',
            'payload' => TelegramMessage::create()
                ->escapedLine('_*`[.!-(){}\\')
                ->toArray(),
        ],
        [
            'id' => 'message:escaped-line:markdown-v2',
            'payload' => TelegramMessage::create()
                ->parseMode(ParseMode::MarkdownV2)
                ->escapedLine('Hello_world! v2.0 (beta) C:\path')
                ->toArray(),
        ],
        [
            'id' => 'message:escaped-line:html',
            'payload' => TelegramMessage::create()
                ->parseMode(ParseMode::HTML)
                ->escapedLine('<b>Hello_world!</b>')
                ->toArray(),
        ],
        [
            'id' => 'message:escaped-line:normal',
            'payload' => TelegramMessage::create()
                ->normal()
                ->escapedLine('Hello_world! *raw*')
                ->toArray(),
        ],
        [
            'id' => 'message:escape-markdown:all-special',
            'input' => '_*[]()~`>#+-=|{}.!',
            'markdown_v2' => TelegramMessage::escapeMarkdown('_*[]()~`>#+-=|{}.!'),
            'legacy' => TelegramMessage::escapeLegacyMarkdown('_*[]()~`>#+-=|{}.!'),
        ],
        [
            'id' => 'message:entities-and-link-preview',
            'payload' => TelegramMessage::create('Laravel')
                ->entities([['offset' => 0, 'length' => 7, 'type' => 'bold']])
                ->linkPreviewOptions(['is_disabled' => true])
                ->toArray(),
        ],
        $chunkCase('message:chunk:short-no-split', 'short message', 4096),
        $chunkCase('message:chunk:multibyte-utf8', str_repeat('й', 12), 5),
        $chunkCase('message:chunk:newline-over-space', "a b\nc d", 6),
        $chunkCase('message:chunk:space-over-hard-split', 'aa bb', 4),
        $chunkCase('message:chunk:delimiter-on-boundary', 'aaaa bb', 5),
        $chunkCase('message:chunk:delimiter-free-tail', 'aaaa b c', 4),
        $chunkCase('message:chunk:single-char', 'ab', 1),
        $chunkCase('message:chunk:reply-markup-last-only', "first\nlast", 6, true),
        $chunkCase('message:chunk:clamp-over-4096', str_repeat('a', 4100), 5000),
    ];

    // -------------------------------------------------------------------------
    // 4. TelegramFile
    // -------------------------------------------------------------------------
    $fileCases = [
        [
            'id' => 'file:create:empty',
            'payload' => TelegramFile::create()->toArray(),
            'type' => TelegramFile::create()->type->value,
            'has_file' => TelegramFile::create()->hasFile(),
        ],
        [
            'id' => 'file:url:document',
            'payload' => TelegramFile::create('Spec')->to(12345)->document('https://example.com/spec.pdf')->toArray(),
            'type' => 'document',
            'has_file' => TelegramFile::create('Spec')->document('https://example.com/spec.pdf')->hasFile(),
        ],
        [
            'id' => 'file:file-id:photo',
            'payload' => TelegramFile::create('Look')->to(12345)->file('AgACAgIAAxkBAAIB_123-abc', FileType::Photo)->toArray(),
            'type' => 'photo',
            'has_file' => false,
        ],
        [
            'id' => 'file:explicit-file-id-and-url',
            'file_id_payload' => TelegramFile::create('By ID')->fileId('ABC_123-xyz', FileType::Audio)->toArray(),
            'url_payload' => TelegramFile::create('By URL')->url('https://example.com/clip.mp4', FileType::Video)->toArray(),
            'invalid_file_id' => capture(fn () => TelegramFile::create()->fileId('not/valid')),
            'invalid_url' => capture(fn () => TelegramFile::create()->url('not a url')),
            'invalid_type' => capture(fn () => TelegramFile::create()->file('https://example.com/x', 'unknown_type')),
            'invalid_identifier' => capture(fn () => TelegramFile::create()->file('invalid/path/with/slashes', FileType::Document)),
        ],
        [
            'id' => 'file:all-type-helpers',
            'photo' => TelegramFile::create('c')->photo('https://example.com/p.jpg')->toArray(),
            'audio' => TelegramFile::create('c')->audio('https://example.com/a.mp3')->toArray(),
            'document' => TelegramFile::create('c')->document('https://example.com/d.pdf')->toArray(),
            'video' => TelegramFile::create('c')->video('https://example.com/v.mp4')->toArray(),
            'animation' => TelegramFile::create('c')->animation('https://example.com/g.gif')->toArray(),
            'voice' => TelegramFile::create('c')->voice('https://example.com/v.ogg')->toArray(),
            'video_note' => TelegramFile::create('c')->videoNote('https://example.com/vn.mp4')->toArray(),
            'sticker' => TelegramFile::create('c')->sticker('https://example.com/s.webp')->toArray(),
            'live_photo' => TelegramFile::create('c')->livePhoto('https://example.com/lp.jpg')->toArray(),
        ],
        [
            'id' => 'file:caption-options',
            'payload' => TelegramFile::create('Caption')
                ->photo('https://example.com/p.jpg')
                ->captionEntities([['offset' => 0, 'length' => 7, 'type' => 'italic']])
                ->showCaptionAboveMedia()
                ->toArray(),
        ],
        [
            'id' => 'file:multipart:raw-bytes-with-filename',
            'payload' => normalizePayload(
                TelegramFile::create('Attached')
                    ->to(12345)
                    ->document('Hello Text Content', 'hello.txt')
                    ->toArray()
            ),
            'has_file' => TelegramFile::create('Attached')->document('Hello Text Content', 'hello.txt')->hasFile(),
        ],
        [
            'id' => 'file:multipart:local-file',
            'payload' => normalizePayload(
                TelegramFile::create('From disk')
                    ->to(12345)
                    ->file($sampleFile, FileType::Document, 'sample.txt')
                    ->toArray()
            ),
            'has_file' => true,
        ],
        [
            'id' => 'file:multipart:strips-caption-for-video-note',
            'payload' => normalizePayload(
                TelegramFile::create('Must be stripped')
                    ->file(Utils::streamFor('video-bytes'), FileType::VideoNote, 'note.mp4')
                    ->toArray()
            ),
        ],
    ];

    // -------------------------------------------------------------------------
    // 5. Location, Venue, Contact, Dice, Poll, Updates
    // -------------------------------------------------------------------------
    $builderCases = [
        [
            'id' => 'location:full',
            'payload' => TelegramLocation::create(38.8951, -77.0364)
                ->to(12345)
                ->horizontalAccuracy(10.5)
                ->livePeriod(300)
                ->heading(90)
                ->proximityAlertRadius(500)
                ->toArray(),
        ],
        [
            'id' => 'location:string-coords',
            'payload' => TelegramLocation::create('38.8951', '-77.0364')->to(12345)->toArray(),
        ],
        [
            'id' => 'venue:full',
            'payload' => TelegramVenue::create(38.8951, -77.0364, 'Grand Palace', 'Bangkok, Thailand')
                ->to(12345)
                ->foursquareId('fsq-1')
                ->foursquareType('arts_entertainment/default')
                ->googlePlaceId('gp-1')
                ->googlePlaceType('tourist_attraction')
                ->toArray(),
        ],
        [
            'id' => 'contact:full',
            'payload' => TelegramContact::create('+12025550123')
                ->to(12345)
                ->firstName('Jane')
                ->lastName('Placeholder')
                ->vCard('BEGIN:VCARD')
                ->toArray(),
        ],
        [
            'id' => 'dice:default-empty',
            'payload' => TelegramDice::create()->to(12345)->toArray(),
        ],
        [
            'id' => 'dice:with-emoji',
            'payload' => TelegramDice::create('🎯')->to(12345)->toArray(),
        ],
        [
            'id' => 'poll:basic',
            'payload' => TelegramPoll::create('Favourite language?')
                ->to(12345)
                ->choices(['a' => 'Rust', 'b' => 'Go'])
                ->toArray(),
        ],
        [
            'id' => 'poll:full-quiz',
            'payload' => TelegramPoll::create('2 + 2 = ?')
                ->to(12345)
                ->choices(['3', ['text' => '4', 'text_parse_mode' => 'HTML']])
                ->description('Math *check*')
                ->descriptionParseMode(ParseMode::Markdown)
                ->descriptionEntities([['offset' => 0, 'length' => 4, 'type' => 'bold']])
                ->explanation('Four is correct')
                ->explanationParseMode(ParseMode::HTML)
                ->explanationEntities([['offset' => 0, 'length' => 4, 'type' => 'italic']])
                ->quiz([2 => 1])
                ->allowsRevoting()
                ->shuffleOptions()
                ->allowAddingOptions()
                ->hideResultsUntilCloses()
                ->membersOnly()
                ->countryCodes(['a' => 'NL', 'b' => 'BE'])
                ->isAnonymous(false)
                ->allowsMultipleAnswers()
                ->openPeriod(120)
                ->closeDate(1800000000)
                ->media(['type' => 'photo', 'media' => 'https://example.com/q.jpg'])
                ->explanationMedia(['type' => 'photo', 'media' => 'https://example.com/e.jpg'])
                ->toArray(),
        ],
        [
            'id' => 'updates:builder',
            'payload' => TelegramUpdates::create()
                ->limit(5)
                ->latest()
                ->options(['timeout' => 2])
                ->toArray(),
        ],
    ];

    // -------------------------------------------------------------------------
    // 6. MediaGroup
    // -------------------------------------------------------------------------
    $mediaGroupCases = [
        [
            'id' => 'media-group:remote-items-with-parse-mode',
            'payload' => TelegramMediaGroup::create()
                ->to(12345)
                ->photo('https://example.com/one.jpg', 'First')
                ->video('https://example.com/clip.mp4', 'Clip')
                ->audio('https://example.com/tune.mp3')
                ->document('https://example.com/spec.pdf')
                ->livePhoto('https://example.com/live.jpg', 'Live')
                ->toArray(),
            'has_attachments' => false,
        ],
        [
            'id' => 'media-group:normal-omits-caption-parse-mode',
            'payload' => TelegramMediaGroup::create()
                ->to(12345)
                ->normal()
                ->photo('https://example.com/one.jpg', 'Plain caption')
                ->toArray(),
        ],
        [
            'id' => 'media-group:allowed-payload-filtering',
            'payload' => TelegramMediaGroup::create()
                ->to(12345)
                ->businessConnectionId('biz-1')
                ->messageThreadId(7)
                ->directMessagesTopicId(8)
                ->disableNotification()
                ->protectContent()
                ->allowPaidBroadcast()
                ->messageEffectId('fx-1')
                ->replyParameters(['message_id' => 10])
                ->suggestedPostParameters(['price' => 5])
                ->button('Ignored', 'https://example.com')
                ->options(['disallowed_extra' => 'dropped'])
                ->photo('https://example.com/one.jpg')
                ->toArray(),
        ],
        [
            'id' => 'media-group:multipart-attachments',
            'payload' => normalizePayload(
                TelegramMediaGroup::create()
                    ->to(12345)
                    ->photo('raw-photo-bytes', 'Uploaded', 'pic.jpg')
                    ->document('raw-doc-bytes', null, 'doc.txt')
                    ->toArray()
            ),
            'has_attachments' => true,
        ],
    ];

    // -------------------------------------------------------------------------
    // 7. RichMessage & RichMessageDraft
    // -------------------------------------------------------------------------
    $richMessageCases = [
        [
            'id' => 'rich-message:empty',
            'payload' => TelegramRichMessage::create()->toArray(),
        ],
        [
            'id' => 'rich-message:content-flags-and-media',
            'payload' => TelegramRichMessage::create('# Hello')
                ->to(12345)
                ->html('<h1>Hello</h1>')
                ->rtl()
                ->skipEntityDetection()
                ->media('hero_1', ['type' => 'photo', 'media' => 'https://example.com/a.jpg'])
                ->toArray(),
            'invalid_media_empty' => capture(fn () => TelegramRichMessage::create()->media('', ['type' => 'photo'])),
            'invalid_media_chars' => capture(fn () => TelegramRichMessage::create()->media('bad/id', ['type' => 'photo'])),
            'invalid_media_long' => capture(fn () => TelegramRichMessage::create()->media(str_repeat('a', 65), ['type' => 'photo'])),
        ],
        [
            'id' => 'rich-message:all-blocks',
            'payload' => TelegramRichMessage::create()
                ->to(12345)
                ->paragraph('Simple paragraph')
                ->heading('Title', 2)
                ->preformatted('fn main() {}', 'rust')
                ->preformatted('plain code')
                ->footer('Footer text')
                ->divider()
                ->math('E = mc^2')
                ->anchor('section-1')
                ->blockquote('Quoted text', 'Author')
                ->expandableBlockquote('Long quote', 'Source')
                ->pullquote('Highlight', 'Credit')
                ->details('Summary', [['type' => 'paragraph', 'text' => 'Body']], true)
                ->table([[['text' => 'Cell']]], true, true, 'Table caption', true)
                ->listBlock(['a' => 'Item 1', 'b' => ['blocks' => [['type' => 'paragraph', 'text' => 'Item 2']]]])
                ->buttons(['x' => ['text' => 'Click', 'url' => 'https://example.com']], 'center')
                ->thinking('Reasoning...')
                ->map(52.3676, 4.9041, 12, 320, 240)
                ->photoBlock(['media' => 'https://example.com/p.jpg'], ['text' => 'Photo cap'])
                ->videoBlock(['media' => 'https://example.com/v.mp4'])
                ->audioBlock(['media' => 'https://example.com/a.mp3'])
                ->documentBlock(['media' => 'https://example.com/d.pdf'])
                ->animationBlock(['media' => 'https://example.com/g.gif'])
                ->voiceNoteBlock(['media' => 'https://example.com/vn.ogg'])
                ->block(['type' => 'collage', 'items' => []])
                ->toArray(),
        ],
        [
            'id' => 'rich-message-draft:builder-and-errors',
            'payload' => TelegramRichMessageDraft::create('Drafting...')
                ->to(12345)
                ->draftId(7)
                ->canStop()
                ->keepOnStop()
                ->toArray(),
            'negative_draft_id' => TelegramRichMessageDraft::create()->draftId(-1)->getPayloadValue('draft_id'),
            'zero_draft_id' => capture(fn () => TelegramRichMessageDraft::create()->draftId(0)),
            'send_without_draft_id' => capture(fn () => TelegramRichMessageDraft::create('Hi')->to(12345)->send()),
        ],
    ];

    // Draft send & finalize wire cases
    $mockDraft = makeMockTelegram([
        new Response(200, [], '{"ok":true,"result":true}'),
        new Response(200, [], '{"ok":true,"result":{"message_id":99}}'),
    ]);
    $draft = TelegramRichMessageDraft::create('Streaming')->to(12345)->draftId(42)->canStop()->keepOnStop();
    $draft->telegram = $mockDraft['telegram'];
    $draft->send();
    $draft->finalize();
    $richMessageCases[] = [
        'id' => 'rich-message-draft:send-and-finalize-wire',
        'send_request' => normalizeTransaction($mockDraft['history'][0]),
        'finalize_request' => normalizeTransaction($mockDraft['history'][1]),
        'draft_payload_unchanged' => $draft->toArray(),
    ];

    // -------------------------------------------------------------------------
    // 8. Client wire & error handling
    // -------------------------------------------------------------------------
    $clientCases = [];

    // Default & trimmed base URI
    $clientCases[] = [
        'id' => 'client:config:base-uri',
        'default_base_uri' => (new Telegram)->getApiBaseUri(),
        'trimmed_base_uri' => (new Telegram(apiBaseUri: 'https://example.com///'))->getApiBaseUri(),
        'default_timeout' => Telegram::DEFAULT_TIMEOUT,
        'default_connect_timeout' => Telegram::DEFAULT_CONNECT_TIMEOUT,
    ];

    // Endpoint paths for all client methods
    $endpointSpecs = [
        ['sendMessage', [['chat_id' => 12345, 'text' => 'Hello', 'reply_parameters' => ['message_id' => 99]]]],
        ['sendFile', [['chat_id' => 12345, 'photo' => 'https://example.com/p.jpg'], 'photo', false]],
        ['sendFile', [['chat_id' => 12345, 'video_note' => 'https://example.com/v.mp4'], 'video_note', false]],
        ['sendFile', [['chat_id' => 12345, 'live_photo' => 'https://example.com/l.jpg'], 'live_photo', false]],
        ['sendRichMessage', [['chat_id' => 12345, 'rich_message' => '{}']]],
        ['sendRichMessageDraft', [['chat_id' => 12345, 'draft_id' => 1, 'rich_message' => '{}']]],
        ['sendPoll', [['chat_id' => 12345, 'question' => 'Q?']]],
        ['sendContact', [['chat_id' => 12345, 'phone_number' => '+10000000000']]],
        ['getUpdates', [['limit' => 5, 'offset' => -1]]],
        ['sendLocation', [['chat_id' => 12345, 'latitude' => 1.5, 'longitude' => 2.5]]],
        ['sendVenue', [['chat_id' => 12345, 'title' => 'T', 'address' => 'A']]],
        ['sendDice', [['chat_id' => 12345, 'emoji' => '🎯']]],
        ['sendMediaGroup', [['chat_id' => 12345, 'media' => '[]'], false]],
        ['sendChatAction', [['chat_id' => 12345, 'action' => 'typing']]],
        ['editMessageText', [['chat_id' => 12345, 'message_id' => 1, 'text' => 'Updated']]],
        ['editMessageCaption', [['chat_id' => 12345, 'message_id' => 1, 'caption' => 'Cap']]],
        ['editMessageMedia', [['chat_id' => 12345, 'message_id' => 1, 'media' => '{"type":"photo","media":"id"}'], false]],
        ['editMessageReplyMarkup', [['chat_id' => 12345, 'message_id' => 1, 'reply_markup' => '{}']]],
        ['stopPoll', [['chat_id' => 12345, 'message_id' => 1]]],
        ['deleteMessage', [['chat_id' => 12345, 'message_id' => 1]]],
        ['deleteMessages', [['chat_id' => 12345, 'message_ids' => [1, 2]]]],
    ];

    $endpointRequests = [];
    foreach ($endpointSpecs as [$method, $args]) {
        $mock = makeMockTelegram([new Response(200, [], '{"ok":true}')]);
        $mock['telegram']->{$method}(...$args);
        $endpointRequests[] = [
            'method' => $method,
            'request' => normalizeTransaction($mock['history'][0]),
        ];
    }
    $clientCases[] = [
        'id' => 'client:endpoints:all',
        'calls' => $endpointRequests,
    ];

    // Missing token
    $clientCases[] = [
        'id' => 'client:error:missing-token',
        'outcome' => capture(fn () => (new Telegram(null))->sendMessage(['chat_id' => 1, 'text' => 'Hi'])),
    ];

    // Error responses: 400 with description, 400 without description, 400 non-JSON, 502 server error
    foreach ([
        ['client:error:400-description', 400, '{"ok":false,"description":"chat not found"}'],
        ['client:error:400-no-description', 400, '{"ok":false}'],
        ['client:error:400-invalid-json', 400, '{invalid json'],
        ['client:error:502-server', 502, '{"ok":false,"description":"Bad Gateway"}'],
    ] as [$cid, $status, $body]) {
        $mock = makeMockTelegram([new Response($status, [], $body)]);
        $clientCases[] = [
            'id' => $cid,
            'status' => $status,
            'body' => $body,
            'outcome' => capture(fn () => $mock['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi'])),
        ];
    }

    // 429 retry cases
    // 1) retry_after = 0 -> retries once and succeeds
    resetSleeps();
    $mock429Ok = makeMockTelegram([
        new Response(429, [], '{"ok":false,"description":"Too Many Requests","parameters":{"retry_after":0}}'),
        new Response(200, [], '{"ok":true,"result":{"message_id":7}}'),
    ]);
    $res429Ok = Telegram::decodeResponse($mock429Ok['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi']));
    $clientCases[] = [
        'id' => 'client:retry:429-recovers',
        'attempts' => count($mock429Ok['history']),
        'sleeps' => takeSleeps(),
        'response' => $res429Ok,
    ];

    // 2) missing parameters -> defaults retry_after to 1
    resetSleeps();
    $mock429Default = makeMockTelegram([
        new Response(429, [], '{"ok":false}'),
        new Response(200, [], '{"ok":true}'),
    ]);
    $mock429Default['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi']);
    $clientCases[] = [
        'id' => 'client:retry:429-default-delay',
        'attempts' => count($mock429Default['history']),
        'sleeps' => takeSleeps(),
    ];

    // 3) malformed retry_after -> defaults to 1
    resetSleeps();
    $mock429Malformed = makeMockTelegram([
        new Response(429, [], '{"ok":false,"parameters":{"retry_after":"soon"}}'),
        new Response(200, [], '{"ok":true}'),
    ]);
    $mock429Malformed['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi']);
    $clientCases[] = [
        'id' => 'client:retry:429-malformed-delay',
        'attempts' => count($mock429Malformed['history']),
        'sleeps' => takeSleeps(),
    ];

    // 4) persistent 429 -> fails after 2 attempts
    resetSleeps();
    $mock429Fail = makeMockTelegram([
        new Response(429, [], '{"ok":false,"description":"Too Many Requests: retry after 0","parameters":{"retry_after":0}}'),
        new Response(429, [], '{"ok":false,"description":"Too Many Requests: retry after 0","parameters":{"retry_after":0}}'),
    ]);
    $outcome429Fail = capture(fn () => $mock429Fail['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi']));
    $clientCases[] = [
        'id' => 'client:retry:429-exhausted',
        'attempts' => count($mock429Fail['history']),
        'sleeps' => takeSleeps(),
        'outcome' => $outcome429Fail,
    ];

    // 5) retry_after > 60 -> fails fast without retrying
    resetSleeps();
    $mock429Cap = makeMockTelegram([
        new Response(429, [], '{"ok":false,"description":"Too Many Requests: retry after 3600","parameters":{"retry_after":3600}}'),
    ]);
    $outcome429Cap = capture(fn () => $mock429Cap['telegram']->sendMessage(['chat_id' => 12345, 'text' => 'Hi']));
    $clientCases[] = [
        'id' => 'client:retry:429-above-cap',
        'attempts' => count($mock429Cap['history']),
        'sleeps' => takeSleeps(),
        'outcome' => $outcome429Cap,
    ];

    // decodeResponse valid and invalid
    $clientCases[] = [
        'id' => 'client:decode-response',
        'valid' => Telegram::decodeResponse(new Response(200, [], '{"ok":true,"result":{"message_id":123}}')),
        'invalid' => capture(fn () => Telegram::decodeResponse(new Response(200, [], '{invalid json'))),
    ];

    // -------------------------------------------------------------------------
    // 9. TelegramChannel
    // -------------------------------------------------------------------------
    $channelCases = [];
    $dispatcher = new Dispatcher($container);
    $channel = new TelegramChannel($dispatcher);

    // 1) Routed recipient & plain string
    $mockChan1 = makeMockTelegram([new Response(200, [], '{"ok":true,"result":{"message_id":10}}')]);
    $container->instance(Telegram::class, $mockChan1['telegram']);
    $routedNotifiable = new class
    {
        public function routeNotificationFor(string $driver, Notification $notification): int|false
        {
            return $driver === 'telegram' ? 67890 : false;
        }
    };
    $strNotification = new class extends Notification
    {
        public function toTelegram(mixed $notifiable): string
        {
            return 'Hello from a plain string!';
        }
    };
    $resChan1 = $channel->send($routedNotifiable, $strNotification);
    $channelCases[] = [
        'id' => 'channel:plain-string-and-route',
        'response' => $resChan1,
        'request' => normalizeTransaction($mockChan1['history'][0]),
    ];

    // 2) sendWhen(false) skips sending
    $mockChan2 = makeMockTelegram([]);
    $container->instance(Telegram::class, $mockChan2['telegram']);
    $disabledNotif = new class extends Notification
    {
        public function toTelegram(mixed $notifiable): TelegramMessage
        {
            return TelegramMessage::create('Skipped')->to(12345)->sendWhen(false);
        }
    };
    $channelCases[] = [
        'id' => 'channel:skip-when-send-when-false',
        'response' => $channel->send($routedNotifiable, $disabledNotif),
        'requests_sent' => count($mockChan2['history']),
    ];

    // 3) No recipient skips sending
    $mockChan3 = makeMockTelegram([]);
    $container->instance(Telegram::class, $mockChan3['telegram']);
    $noChatNotif = new class extends Notification
    {
        public function toTelegram(mixed $notifiable): TelegramMessage
        {
            return TelegramMessage::create('Orphan');
        }
    };
    $channelCases[] = [
        'id' => 'channel:skip-when-no-recipient',
        'response' => $channel->send(new \stdClass, $noChatNotif),
        'requests_sent' => count($mockChan3['history']),
    ];

    // 4) Per-message token override
    $mockChan4 = makeMockTelegram([new Response(200, [], '{"ok":true,"result":{"message_id":11}}')]);
    $container->instance(Telegram::class, $mockChan4['telegram']);
    $overrideNotif = new class extends Notification
    {
        public function toTelegram(mixed $notifiable): TelegramMessage
        {
            return TelegramMessage::create('Custom bot')->to(12345)->token('999999:OVERRIDE-TOKEN');
        }
    };
    $channel->send($routedNotifiable, $overrideNotif);
    $channelCases[] = [
        'id' => 'channel:token-override',
        'request' => normalizeTransaction($mockChan4['history'][0]),
    ];

    // 5) Failure dispatches NotificationFailed and rethrows
    $mockChan5 = makeMockTelegram([new Response(400, [], '{"ok":false,"description":"chat not found"}')]);
    $container->instance(Telegram::class, $mockChan5['telegram']);
    $failedEvents = [];
    $dispatcher->listen(NotificationFailed::class, function (NotificationFailed $event) use (&$failedEvents): void {
        $failedEvents[] = [
            'channel' => $event->channel,
            'to' => $event->data['to'] ?? null,
            'request' => $event->data['request'] ?? null,
            'exception_message' => ($event->data['exception'] ?? null)?->getMessage(),
        ];
    });
    $failNotif = new class extends Notification
    {
        public function toTelegram(mixed $notifiable): TelegramMessage
        {
            return TelegramMessage::create('Boom')->to(12345);
        }
    };
    $failOutcome = capture(fn () => $channel->send($routedNotifiable, $failNotif));
    $channelCases[] = [
        'id' => 'channel:failure-dispatches-event-and-rethrows',
        'outcome' => $failOutcome,
        'events' => $failedEvents,
    ];

    // Cleanup temp file
    @unlink($sampleFile);

    // -------------------------------------------------------------------------
    // Write fixture files and manifest
    // -------------------------------------------------------------------------
    $files = [
        'enums.json' => $enumCases,
        'shared.json' => $sharedCases,
        'message.json' => $messageCases,
        'file.json' => $fileCases,
        'builders.json' => $builderCases,
        'media_group.json' => $mediaGroupCases,
        'rich_message.json' => $richMessageCases,
        'client.json' => $clientCases,
        'channel.json' => $channelCases,
    ];

    $totalCases = 0;
    foreach ($files as $filename => $cases) {
        $totalCases += count($cases);
        file_put_contents(
            $fixturesDir.'/'.$filename,
            json_encode(['cases' => $cases], JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES)."\n"
        );
    }

    $lock = json_decode((string) file_get_contents(__DIR__.'/composer.lock'), true, 512, JSON_THROW_ON_ERROR);
    $packages = [];
    foreach ($lock['packages'] as $pkg) {
        if (in_array($pkg['name'], [
            'guzzlehttp/guzzle',
            'illuminate/events',
            'illuminate/notifications',
            'illuminate/support',
            'laravel-notification-channels/telegram',
        ], true)) {
            $packages[$pkg['name']] = ltrim((string) $pkg['version'], 'v');
        }
    }
    ksort($packages);

    $manifest = [
        'php' => PHP_MAJOR_VERSION.'.'.PHP_MINOR_VERSION,
        'generator' => 'conformance/php/generate.php',
        'packages' => $packages,
        'cases' => $totalCases,
        'files' => array_keys($files),
    ];
    file_put_contents(
        $fixturesDir.'/manifest.json',
        json_encode($manifest, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES)."\n"
    );

    fwrite(STDOUT, sprintf("Generated %d conformance cases across %d files.\n", $totalCases, count($files)));
}
