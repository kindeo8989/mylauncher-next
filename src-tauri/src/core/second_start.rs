// 런처가 켜져 있는데 또 켰을 때 무엇을 할지 정한다 (main.rs의 single-instance가 부른다).
// 평소에는 있는 창을 앞으로 보인다. card-duel 창만 남기고 메인 창을 닫았으면(트레이에 남기가 꺼져 있을 때) 런처는 켜져 있는데 메인 창이 없다.
// 그때만 메인 창을 새로 만든다.

#[derive(Debug, PartialEq, Eq)]
pub enum SecondStart {
    ShowWindows, // 있는 창(숨긴 창·시작 창 포함)을 앞으로
    OpenMain,    // 메인 창을 새로 만든다
    Wait,        // 이미 만드는 중: 다 되면 스스로 앞으로 나온다
}

// main_exists: 지금 메인 창이 있다 (숨긴 것 포함)
// main_opened: 이번에 켠 뒤 메인 창을 만든 적이 있다. 아니면 아직 켜는 중이라(시작 창만 있음) 켜는 쪽이 곧 만든다
// opening: 이 길로 메인 창을 만드는 중 / closing: 런처를 끄는 중
pub fn decide(main_exists: bool, main_opened: bool, opening: bool, closing: bool) -> SecondStart {
    if main_exists || !main_opened || closing {
        SecondStart::ShowWindows
    } else if opening {
        SecondStart::Wait
    } else {
        SecondStart::OpenMain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SecondStart::*;

    #[test]
    fn second_start_opens_main_only_when_it_was_closed() {
        // card-duel만 남음: 메인 창을 다시 만든다
        assert_eq!(decide(false, true, false, false), OpenMain);
        // 빠르게 두 번 켜도 하나만
        assert_eq!(decide(false, true, true, false), Wait);
        // 메인 창이 있으면(트레이로 숨긴 것, 방금 다 만든 것 포함) 보이기만
        assert_eq!(decide(true, true, false, false), ShowWindows);
        assert_eq!(decide(true, true, true, false), ShowWindows);
        // 켤 때 업데이트를 확인하는 중(시작 창만 있음)에는 만들지 않는다
        assert_eq!(decide(false, false, false, false), ShowWindows);
        // 끄는 중(포트를 닫느라 몇 초 걸린다)에는 만들지 않는다
        assert_eq!(decide(false, true, false, true), ShowWindows);
    }
}
