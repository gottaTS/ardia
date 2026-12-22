import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent
WIN = ROOT / 'src/ardia/win'
CORE = ROOT.parents[2] / 'engine/ardiacore/src'

FIXTURE = r"""
#include <algorithm>
#include <atomic>
#include <cassert>
#include <functional>
#include <future>
#include <initializer_list>
#include <iostream>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <thread>

#include "ardia/core/ac_launch_switches.h"
#include "ardia/win/main.h"

namespace base {
class CommandLine {
 public:
  static CommandLine* ForCurrentProcess() {
    static CommandLine current;
    return &current;
  }

  bool HasSwitch(std::string_view name) const {
    return switches.contains(std::string(name));
  }

  void AppendSwitch(std::string_view name) { switches.emplace(name); }

  void InitFromArguments(std::initializer_list<std::string_view> args) {
    switches.clear();
    for (auto arg : args) {
      if (arg == "--") {
        break;
      }
      if (arg.starts_with("--")) {
        arg.remove_prefix(2);
        std::string name(arg.substr(0, arg.find('=')));
        for (char& ch : name) {
          if (ch >= 'A' && ch <= 'Z') {
            ch += 'a' - 'A';
          }
        }
        AppendSwitch(name);
      }
    }
  }

 private:
  std::set<std::string> switches;
};
std::wstring UTF8ToWide(const std::string& value) {
  return {value.begin(), value.end()};
}
}

using DWORD = unsigned long;
std::optional<std::wstring> environment;

DWORD GetEnvironmentVariableW(const wchar_t* name, wchar_t* output, DWORD size) {
  assert(std::wstring_view(name) == L"ARDIA_BACKGROUND");
  if (!environment || environment->empty()) {
    return 0;
  }
  if (environment->size() >= size) {
    return environment->size() + 1;
  }
  std::copy(environment->begin(), environment->end(), output);
  output[environment->size()] = L'\0';
  return environment->size();
}

constexpr int MB_OK = 0;
constexpr int MB_ICONERROR = 1;
constexpr int MB_SETFOREGROUND = 2;
constexpr int MB_TASKMODAL = 4;
constexpr int MB_TOPMOST = 8;
constexpr int MB_ICONINFORMATION = 16;

std::atomic<int> dialogs = 0;
std::atomic<int> closed = 0;
std::shared_future<void> ok_pressed;
void MessageBoxW(void*, const wchar_t*, const wchar_t*, int) {
  ++dialogs;
  dialogs.notify_all();
  if (ok_pressed.valid()) {
    ok_pressed.wait();
  }
  ++closed;
  closed.notify_all();
}

#define FROM_HERE 0
template <typename T>
using scoped_refptr = T*;

namespace base {
struct MayBlock {};
enum class TaskPriority { BEST_EFFORT, USER_VISIBLE, USER_BLOCKING };
enum class TaskShutdownBehavior { CONTINUE_ON_SHUTDOWN, SKIP_ON_SHUTDOWN, BLOCK_SHUTDOWN };
enum class SingleThreadTaskRunnerThreadMode { SHARED, DEDICATED };

struct TaskTraits {
  TaskTraits(MayBlock, TaskPriority, TaskShutdownBehavior at_shutdown)
      : shutdown(at_shutdown) {}
  TaskShutdownBehavior shutdown;
};

struct SingleThreadTaskRunner {
  void PostTask(int, std::function<void()> task) {
    std::thread(std::move(task)).detach();
  }
};

struct ThreadPool {
  static SingleThreadTaskRunner* CreateCOMSTATaskRunner(
      TaskTraits traits, SingleThreadTaskRunnerThreadMode mode) {
    assert(traits.shutdown == TaskShutdownBehavior::CONTINUE_ON_SHUTDOWN);
    assert(mode == SingleThreadTaskRunnerThreadMode::DEDICATED);
    static SingleThreadTaskRunner runner;
    return &runner;
  }
};

template <typename T>
class NoDestructor {
 public:
  explicit NoDestructor(T held) : held_(held) {}
  T& operator*() { return held_; }

 private:
  T held_;
};

template <typename Run>
std::function<void()> BindOnce(Run* run, std::wstring text) {
  return [run, text] { run(text); };
}
}

#define LOG(level) std::clog

namespace switches {
constexpr char kMuteAudio[] = "mute-audio";
constexpr char kUseFakeDeviceForMediaStream[] = "use-fake-device-for-media-stream";
}

namespace ardia_win {
namespace webui {
struct Path {
  std::string AsUTF8Unsafe() const { return "test-bundle"; }
};
Path AssetDirectory() { return {}; }
}
void NoteForTest(const std::string&) {}
void MarkStartSettled() {}
void QuitApp() {}
std::wstring LaunchLogPath() { return L"test.log"; }
"""

SCENARIOS = r"""
}

int main() {
  using namespace ardia_win;
  auto* command_line = base::CommandLine::ForCurrentProcess();
  auto exercise = [&](std::initializer_list<std::string_view> args,
                      std::optional<std::wstring> value, bool background) {
    environment = value;
    for (auto normalize : {NormalizeHosted, NormalizeWebUI}) {
      command_line->InitFromArguments(args);
      assert(IsBackgroundLaunch() == background);
      normalize(command_line);
      assert(command_line->HasSwitch(ardiacore::kBackgroundSwitch) == background);
      dialogs = 0;
      ShowStartFailureAndQuit(L"failure");
      assert(dialogs == (background ? 0 : 1));
      dialogs = 0;
      RefuseMissingBundle();
      assert(dialogs == (background ? 0 : 1));
      dialogs = 0;
      closed = 0;
      std::promise<void> ok;
      ok_pressed = ok.get_future().share();
      ShowRecoveryNotice(L"old session");
      if (background) {
        assert(dialogs == 0);
      } else {
        dialogs.wait(0);
        assert(dialogs == 1);
        assert(closed == 0);
        ok.set_value();
        closed.wait(0);
      }
      ok_pressed = {};
    }
  };
  exercise({}, std::nullopt, false);
  exercise({"--background"}, std::nullopt, true);
  exercise({"--ardia-background"}, std::nullopt, true);
  exercise({"--background=0"}, std::nullopt, true);
  exercise({"--BACKGROUND"}, std::nullopt, true);
  exercise({"--", "--background"}, std::nullopt, false);
  exercise({}, L"1", true);
  exercise({}, L"0", false);
  exercise({}, L"", false);
  exercise({}, L"\u96ea", true);
  exercise({"--background"}, L"0", true);
}
"""


def function(source, signature):
    start = source.index(signature)
    return source[start:source.index('\n}', start) + 2]


class StartupBackground(unittest.TestCase):
    def test_startup_paths_use_shared_background_policy(self):
        main = (WIN / 'main.cc').read_text()
        webui = (WIN / 'webui/webui_shell.cc').read_text()
        for source, signature in [
            (main, 'void ShowStartFailureAndQuit'),
            (main, 'void ShowRecoveryNotice'),
            (webui, 'void RefuseMissingBundle'),
            (webui, 'void RefuseIncompleteMigration'),
        ]:
            self.assertIn('IsBackgroundLaunch()', function(source, signature))

        windows = (WIN / 'webui/webui_windows.cc').read_text()
        self.assertIn('!ardiacore::BackgroundInstance()', windows)
        for signature in ('void AddLaunchSwitches(', 'void BeforeWebUIChromeMain('):
            startup = function(main, signature)
            self.assertIn('if (IsBackgroundLaunch())', startup)
            self.assertIn('AppendSwitch(ardiacore::kBackgroundSwitch)', startup)

    def test_only_a_failed_start_shows_a_box_on_the_main_thread(self):
        main = (WIN / 'main.cc').read_text()
        holders = [match.group(1) for match in
                   re.finditer(r'^\w[\w:<>*& ]* (\w+)\([^;{}]*\) \{\n(?:(?!^\}).*\n)*?.*\bMessageBox\w*\(',
                               main, re.MULTILINE)]
        self.assertEqual(holders, ['ShowStartFailureAndQuit', 'HoldRecoveryNoticeOpen'])
        self.assertEqual(len(re.findall(r'\bMessageBox\w*\(', main)), len(holders))
        self.assertEqual(re.findall(r'.*\bHoldRecoveryNoticeOpen\b.*', main), [
            'void HoldRecoveryNoticeOpen(const std::wstring& text) {',
            '      ->PostTask(FROM_HERE, base::BindOnce(&HoldRecoveryNoticeOpen, text));',
        ])

    def test_background_aliases_suppress_startup_dialogs(self):
        compiler = shutil.which('clang++')
        if compiler is None:
            if 'CI' in os.environ:
                self.fail('clang++ is required for the startup dialog fixture in CI')
            self.skipTest('requires clang++')

        main = (WIN / 'main.cc').read_text()
        webui = (WIN / 'webui/webui_shell.cc').read_text()
        policy = '\n'.join(function(main, signature) for signature in (
            'std::wstring Environment(', 'bool Set(', 'bool IsBackgroundLaunch()',
            'void ShowStartFailureAndQuit', 'void HoldRecoveryNoticeOpen',
            'void ShowRecoveryNotice'))
        policy += '\n' + function(webui, 'void RefuseMissingBundle')
        for name, signature in [('Hosted', 'void AddLaunchSwitches('),
                                ('WebUI', 'void BeforeWebUIChromeMain(')]:
            startup = function(main, signature)
            start = startup.index('  if (IsBackgroundLaunch())')
            end = startup.index('\n  }', start) + len('\n  }')
            policy += f'\nvoid Normalize{name}(base::CommandLine* command_line) {{\n'
            policy += startup[start:end] + '\n}\n'

        with tempfile.TemporaryDirectory(prefix='ardia-windows-startup-') as directory:
            cpp = Path(directory) / 'fixture.cc'
            binary = Path(directory) / 'fixture'
            cpp.write_text(FIXTURE + policy + SCENARIOS)
            subprocess.run([compiler, '-std=c++20', '-I', str(ROOT / 'src'),
                            '-I', str(CORE), str(cpp), '-o', str(binary)], check=True)
            subprocess.run([str(binary)], check=True, capture_output=True, timeout=30)
