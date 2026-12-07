"""Run actual vendored scan code against deterministic host pins/time.
Only imports and the input_device proc-macro wrapper are replaced; scan logic is unchanged.
Run through workspace ./just.sh rmk-madula, not as a firmware build path.
"""
import pathlib, re, subprocess, sys
root = pathlib.Path(__file__).resolve().parents[1]
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
baseline = len(sys.argv) > 2 and sys.argv[2] == '--baseline'
source = subprocess.check_output(['git', 'show', '62840b8:vendor/rmk/src/matrix/direct_pin.rs'], cwd=root, text=True) if baseline else (root/'vendor/rmk/src/matrix/direct_pin.rs').read_text()
source = re.sub(r'#\[cfg\(feature = "async_matrix"\)\]\nuse \{.*?\};', '', source, flags=re.S)
source = re.sub(r'^use (?:embassy_time|embedded_hal|embedded_hal_async|rmk_macro)[^;]*;\n', '', source, flags=re.M)
source = source.replace('#[input_device(publish = KeyboardEvent)]', '')
source = 'use crate::{Timer, Instant, InputPin, Wait, pending, select_array, embassy_futures};\n' + source
harness = r"""
#![allow(dead_code, unused_imports, async_fn_in_trait)]
use std::{future::{Future, pending, poll_fn}, pin::Pin, task::{Context, Poll, Waker, Wake}, sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}}};
macro_rules! info { ($($t:tt)*) => {}; }
thread_local! {static CLOCK: std::cell::Cell<u64> = const {std::cell::Cell::new(0)};}
#[derive(Clone,Copy)] struct Instant(u64);
impl Instant {fn now()->Self{Self(CLOCK.with(|t|t.get()))} fn elapsed(&self)->Self{Self(CLOCK.with(|t|t.get())-self.0)} fn as_millis(&self)->u64{self.0/1000}}
struct Timer;
impl Timer {async fn after_micros(n:u64){CLOCK.with(|t|t.set(t.get()+n));embassy_futures::yield_now().await;}}
mod embassy_futures {pub async fn yield_now(){let mut yielded=false;std::future::poll_fn(|cx|{if yielded{std::task::Poll::Ready(())}else{yielded=true;cx.waker().wake_by_ref();std::task::Poll::Pending}}).await;}}
async fn select_array<F:Future,const N:usize>(mut fs:[F;N])->(F::Output,usize){poll_fn(|cx|{for (i,f) in fs.iter_mut().enumerate(){if let Poll::Ready(v)=unsafe{Pin::new_unchecked(f)}.poll(cx){return Poll::Ready((v,i));}}Poll::Pending}).await}
trait InputPin {fn is_low(&mut self)->Result<bool,()>;fn is_high(&mut self)->Result<bool,()>;}
trait Wait {async fn wait_for_low(&mut self)->Result<(),()>;async fn wait_for_high(&mut self)->Result<(),()>;}
#[derive(Clone)]struct TestPin(Arc<AtomicBool>);
impl InputPin for TestPin {fn is_low(&mut self)->Result<bool,()>{Ok(!self.0.load(Ordering::SeqCst))}fn is_high(&mut self)->Result<bool,()>{Ok(self.0.load(Ordering::SeqCst))}}
impl Wait for TestPin {async fn wait_for_low(&mut self)->Result<(),()>{poll_fn(|_|if self.is_low().unwrap(){Poll::Ready(Ok(()))}else{Poll::Pending}).await}async fn wait_for_high(&mut self)->Result<(),()>{poll_fn(|_|if self.is_high().unwrap(){Poll::Ready(Ok(()))}else{Poll::Pending}).await}}
mod event {#[derive(Debug,PartialEq)]pub struct KeyboardEvent(pub u8,pub u8,pub bool);impl KeyboardEvent{pub fn key(r:u8,c:u8,p:bool)->Self{Self(r,c,p)}}}
mod debounce {use super::matrix::KeyState;pub enum DebounceState{Debounced,InProgress,Ignored}pub trait DebouncerTrait<const R:usize,const C:usize>{fn detect_change_with_debounce(&mut self,r:usize,c:usize,active:bool,state:&KeyState)->DebounceState;}}
struct Debouncer{delay:usize}
impl<const R:usize,const C:usize>debounce::DebouncerTrait<R,C> for Debouncer{fn detect_change_with_debounce(&mut self,_:usize,_:usize,a:bool,s:&matrix::KeyState)->debounce::DebounceState{use debounce::DebounceState::*;if a==s.pressed{Ignored}else if self.delay>0{self.delay-=1;InProgress}else{Debounced}}}
struct Noop;impl Wake for Noop{fn wake(self:Arc<Self>){}}
fn next<F:Future>(f:F)->F::Output{let w=Waker::from(Arc::new(Noop));let mut cx=Context::from_waker(&w);let mut f=std::pin::pin!(f);for _ in 0..100{if let Poll::Ready(v)=f.as_mut().poll(&mut cx){return v;}}panic!("scan stalled waiting for another press");}
mod matrix {#[derive(Clone,Copy)]pub struct KeyState{pub pressed:bool}impl KeyState{pub const fn new()->Self{Self{pressed:false}}pub fn toggle_pressed(&mut self){self.pressed=!self.pressed;}}pub trait MatrixTrait<const R:usize,const C:usize>{async fn wait_for_key(&mut self);}mod direct {
__SOURCE__
#[cfg(test)]mod tests {use super::*;use crate::*;
fn pin(high:bool)->TestPin{TestPin(Arc::new(AtomicBool::new(high)))}
#[test]fn delayed_release_both_polarities(){for low in [true,false]{let p=pin(!low);let mut m=DirectPinMatrix::<_,_,1,1,1,4,0>::new([[Some(p.clone())]],Debouncer{delay:0},low);assert_eq!(next(m.read_keyboard_event()),event::KeyboardEvent(4,0,true));CLOCK.with(|t|t.set(t.get()+10_000));p.0.store(low,Ordering::SeqCst);assert_eq!(next(m.read_keyboard_event()),event::KeyboardEvent(4,0,false));}}
#[test]fn release_during_debounce_keeps_scanning(){let p=pin(false);let mut m=DirectPinMatrix::<_,_,1,1,1>::new([[Some(p.clone())]],Debouncer{delay:3},true);assert!(next(m.read_keyboard_event()).2);p.0.store(true,Ordering::SeqCst);m.debouncer.delay=3;CLOCK.with(|t|t.set(t.get()+10_000));assert!(!next(m.read_keyboard_event()).2);}
#[test]fn resumes_next_row_at_column_zero(){let mut m=DirectPinMatrix::<_,_,2,2,4>::new([[Some(pin(true)),Some(pin(false))],[Some(pin(false)),None]],Debouncer{delay:0},true);assert_eq!(next(m.read_keyboard_event()),event::KeyboardEvent(0,1,true));assert_eq!(next(m.read_keyboard_event()),event::KeyboardEvent(1,0,true));}
#[test]fn idle_yields_until_a_new_press(){let p=pin(true);let mut m=DirectPinMatrix::<_,_,1,1,1>::new([[Some(p.clone())]],Debouncer{delay:0},true);let w=Waker::from(Arc::new(Noop));let mut cx=Context::from_waker(&w);let mut f=std::pin::pin!(m.read_keyboard_event());assert!(f.as_mut().poll(&mut cx).is_pending());p.0.store(false,Ordering::SeqCst);assert!(next(f).2);}
}}
}
"""
p=out/'direct-pin.rs';p.write_text(harness.replace('__SOURCE__',source))
subprocess.run(['rustc','+stable','--edition=2024','--test','--cfg','feature="async_matrix"',str(p),'-o',str(out/'direct-pin-tests')],check=True)
result = subprocess.run([str(out/'direct-pin-tests')], capture_output=True, text=True)
print(result.stdout)
if baseline:
    assert result.returncode != 0 and 'delayed_release_both_polarities ... FAILED' in result.stdout
    print('Unfixed baseline reproduces the missed-release regression as expected.')
else:
    result.check_returncode()
