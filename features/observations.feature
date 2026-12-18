Feature: Decide which copies deserve attention
  As a developer with projects across several roots
  I want related checkouts and local work called out together
  So that I can compare copies without losing an unfinished change

  Scenario: Find the one edited copy
    Given five independent checkouts share an origin
    And one checkout has an uncommitted change
    When the background checks finish
    Then I see five related checkouts with one reporting local changes
    And I can compare each location and its last observed dates
    And no checkout is marked safe to discard

  Scenario: Find a project without a remote
    Given a repository has no remote configured
    When I review local work
    Then I see that the repository may be my only copy

  Scenario: Distinguish missing evidence from no remote
    Given the remote configuration cannot be read
    When I review the observations
    Then the remote state is unknown

  Scenario Outline: Notice work beyond the current files
    Given a checkout has <evidence>
    When I review local work
    Then I see the <signal> for that checkout
    And I see no claim that the remote has a backup

    Examples:
      | evidence                                    | signal                 |
      | a saved stash                               | stash count            |
      | a local branch without an upstream          | missing upstream count |
      | a commit absent from local tracking records | local commit count     |

  Scenario: Keep browsing while indexing
    Given a known catalog is refreshing
    When I search for a remembered README phrase
    Then I can open a matching project during the refresh
    And incomplete observations remain distinguishable from checked results

  Scenario: An unavailable copy is not counted as clean
    Given a checkout is on a disconnected drive
    When I compare related checkouts
    Then its previous record remains stale
    And it contributes no fresh evidence of local work

  @pa_7_1
  Scenario: Go straight to the copy that needs attention
    Given one of five related checkouts has uncommitted work
    And a different checkout is my keeper
    When I follow the notice for those five copies
    Then I see only those copies with the edited copy first and the keeper identified
    And I can compare their paths and last observed dates without opening each project
    And I can start an archive review for the edited copy without searching again
